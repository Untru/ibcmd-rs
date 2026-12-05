//! `infobase config export|import --db-path` (#373–#375) on file infobases
//! written by 1C:Enterprise 8.5.1.1150 (`tests/fixtures/file-infobase`). No
//! platform runs here: the export is compared with the platform's export of
//! the same file, and an import is read back through the export.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase")
}

/// A fresh scratch directory for one test, removed on drop.
struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ibcmd-file-infobase-{}-{sequence}-{tag}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

/// Unpacks `<name>.1CD.gz` into `<dir>/<name>/1Cv8.1CD`; returns the infobase
/// directory.
fn infobase(dir: &Path, name: &str) -> PathBuf {
    let mut packed = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(fixtures().join(format!("{name}.1CD.gz"))).unwrap(),
    )
    .read_to_end(&mut packed)
    .unwrap();
    let db = dir.join(name);
    fs::create_dir_all(&db).unwrap();
    fs::write(db.join("1Cv8.1CD"), packed).unwrap();
    db
}

fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        .output()
        .expect("run ibcmd-rs")
}

fn ok(output: &Output) {
    assert!(
        output.status.success(),
        "exit {:?}\nstdout: {}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn db_path(db: &Path) -> std::ffi::OsString {
    let mut arg = std::ffi::OsString::from("--db-path=");
    arg.push(db);
    arg
}

fn export(db: &Path, out: &Path) -> Output {
    run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        &db_path(db),
        out.as_os_str(),
    ])
}

fn import(db: &Path, tree: &Path) -> Output {
    run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "import".as_ref(),
        &db_path(db),
        tree.as_os_str(),
    ])
}

fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            let relative = entry
                .path()
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (relative, fs::read(entry.path()).unwrap())
        })
        .collect()
}

/// The trees hold the same files, byte for byte, but for `ignored`.
fn assert_same_tree(expected: &Path, actual: &Path, ignored: &[&str]) {
    let keep = |map: BTreeMap<String, Vec<u8>>| {
        map.into_iter()
            .filter(|(path, _)| !ignored.contains(&path.as_str()))
            .collect::<BTreeMap<_, _>>()
    };
    let (expected, actual) = (keep(files(expected)), keep(files(actual)));
    let missing: Vec<_> = expected
        .keys()
        .filter(|k| !actual.contains_key(*k))
        .collect();
    let extra: Vec<_> = actual
        .keys()
        .filter(|k| !expected.contains_key(*k))
        .collect();
    let differ: Vec<_> = expected
        .iter()
        .filter(|(k, v)| actual.get(*k).is_some_and(|a| a != *v))
        .map(|(k, _)| k)
        .collect();
    assert!(
        missing.is_empty() && extra.is_empty() && differ.is_empty(),
        "missing {missing:?}, extra {extra:?}, differ {differ:?}"
    );
}

fn run_without_platform(args: &[std::ffi::OsString]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command.args(args).env("PATH", "");
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if name.starts_with("IBCMD_")
            || name.starts_with("V8")
            || name.starts_with("ONEC")
            || name.starts_with("JAVA_")
            || name.starts_with("JDK_")
            || name.starts_with("EDT_")
        {
            command.env_remove(key);
        }
    }
    command.output().expect("run platform-free ibcmd-rs")
}

#[test]
fn retained_functional_option_content_compiles_and_applies_exactly_both_profiles() {
    const OPTION: &str = "FunctionalOptions/CovTemplate_FO.xml";
    for (profile, scaffold) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("retained-fo-content");
        let source = dir.join("source");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        for (path, base) in [
            ("Configuration.xml", fixtures().join(scaffold)),
            ("Languages/Русский.xml", fixtures().join(scaffold)),
            ("Catalogs/CovTemplate.xml", public.clone()),
            ("Constants/CovFlag.xml", public.clone()),
            (OPTION, public),
        ] {
            let dest = source.join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(base.join(path), dest).unwrap();
        }
        let root = source.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        assert_eq!(xml.matches("\t\t</ChildObjects>").count(), 1);
        fs::write(root, xml.replacen("\t\t</ChildObjects>", "\t\t\t<FunctionalOption>CovTemplate_FO</FunctionalOption>\r\n\t\t\t<Constant>CovFlag</Constant>\r\n\t\t\t<Catalog>CovTemplate</Catalog>\r\n\t\t</ChildObjects>", 1)).unwrap();
        let descriptor = source.join(OPTION);
        let xml = fs::read_to_string(&descriptor).unwrap();
        assert_eq!(xml.matches("<Content/>").count(), 1);
        fs::write(descriptor, xml.replacen("<Content/>", "<Content>\r\n\t\t\t\t<xr:Object>Configuration</xr:Object>\r\n\t\t\t\t<xr:Object>Catalog.CovTemplate</xr:Object>\r\n\t\t\t</Content>", 1)).unwrap();
        let db = dir.join("db");
        fs::create_dir_all(&db).unwrap();
        let platform = format!("--platform={profile}");
        let config = |verb: &str, args: &[std::ffi::OsString]| {
            let mut command = vec![
                "infobase".into(),
                "config".into(),
                verb.into(),
                db_path(&db),
                platform.clone().into(),
            ];
            command.extend_from_slice(args);
            run_without_platform(&command)
        };
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            platform.clone().into(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        ok(&config("import", &[source.into_os_string()]));
        let apply = || {
            ok(&config(
                "apply",
                &["--dynamic=disable".into(), "--force".into()],
            ))
        };
        apply();
        let baseline = dir.join("baseline");
        ok(&config("export", &[baseline.clone().into_os_string()]));
        let edited = dir.join("edited");
        for (rel, bytes) in files(&baseline) {
            let path = edited.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let fo = edited.join(OPTION);
        let xml = fs::read_to_string(&fo).unwrap();
        let marker = "<xr:Object>Catalog.CovTemplate</xr:Object>";
        assert_eq!(xml.matches(marker).count(), 1);
        fs::write(
            &fo,
            xml.replacen(
                marker,
                &format!("{marker}\r\n\t\t\t\t<xr:Object>Constant.CovFlag</xr:Object>"),
                1,
            ),
        )
        .unwrap();
        ok(&config("import", &[edited.clone().into_os_string()]));
        apply();
        let out = dir.join("out");
        ok(&config("export", &[out.clone().into_os_string()]));
        assert_same_tree(&edited, &out, &["ConfigDumpInfo.xml"]);
        ok(&config("import", &[baseline.clone().into_os_string()]));
        apply();
        let restored = dir.join("restored");
        ok(&config("export", &[restored.clone().into_os_string()]));
        assert_same_tree(&baseline, &restored, &["ConfigDumpInfo.xml"]);
        let bytes = fs::read(db.join("1Cv8.1CD")).unwrap();
        apply();
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), bytes);
    }
}

#[test]
fn retained_functional_option_privilege_and_order_roundtrip() {
    const FIRST: &str = "FunctionalOptions/CovTemplate_FO.xml";
    const SECOND: &str = "FunctionalOptions/CovPrivilegedGetMode_false_FO.xml";
    const FIRST_MEMBER: &str = "<FunctionalOption>CovTemplate_FO</FunctionalOption>";
    const SECOND_MEMBER: &str =
        "<FunctionalOption>CovPrivilegedGetMode_false_FO</FunctionalOption>";
    let copy_tree = |from: &Path, to: &Path| {
        for (rel, bytes) in files(from) {
            let path = to.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    };
    for (profile, scaffold) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("fo-order");
        let source = dir.join("source");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        for (path, base) in [
            ("Configuration.xml", fixtures().join(scaffold)),
            ("Languages/Русский.xml", fixtures().join(scaffold)),
            ("Catalogs/CovTemplate.xml", public.clone()),
            ("Constants/CovFlag.xml", public.clone()),
            (FIRST, public.clone()),
            (SECOND, public),
        ] {
            let dest = source.join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(base.join(path), &dest).unwrap();
            if path == FIRST || path == SECOND {
                let xml = fs::read_to_string(&dest).unwrap();
                assert_eq!(xml.matches("<Content/>").count(), 1);
                fs::write(
                    &dest,
                    xml.replace(
                        "<Content/>",
                        "<Content><xr:Object>Catalog.CovTemplate</xr:Object></Content>",
                    ),
                )
                .unwrap();
            }
        }
        let root = source.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        fs::write(root,xml.replace("</ChildObjects>",&format!("<Catalog>CovTemplate</Catalog><Constant>CovFlag</Constant>{FIRST_MEMBER}{SECOND_MEMBER}</ChildObjects>"))).unwrap();
        let db = dir.join("db");
        fs::create_dir_all(&db).unwrap();
        let platform = format!("--platform={profile}");
        let config = |verb: &str, args: &[std::ffi::OsString]| {
            let mut cmd = vec![
                "infobase".into(),
                "config".into(),
                verb.into(),
                db_path(&db),
                platform.clone().into(),
            ];
            cmd.extend_from_slice(args);
            run_without_platform(&cmd)
        };
        let apply = || {
            ok(&config(
                "apply",
                &["--dynamic=disable".into(), "--force".into()],
            ))
        };
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            platform.clone().into(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        ok(&config("import", &[source.into_os_string()]));
        apply();
        let baseline = dir.join("baseline");
        ok(&config("export", &[baseline.clone().into_os_string()]));
        let edited = dir.join("edited");
        copy_tree(&baseline, &edited);
        let root = edited.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        assert_eq!(xml.matches(FIRST_MEMBER).count(), 1);
        assert_eq!(xml.matches(SECOND_MEMBER).count(), 1);
        assert!(xml.find(FIRST_MEMBER) < xml.find(SECOND_MEMBER));
        // Replace the ordered unequal slices without substituting the same event twice.
        let first = xml.find(FIRST_MEMBER).unwrap();
        let second = xml.find(SECOND_MEMBER).unwrap();
        let swapped = format!(
            "{}{SECOND_MEMBER}{}{FIRST_MEMBER}{}",
            &xml[..first],
            &xml[first + FIRST_MEMBER.len()..second],
            &xml[second + SECOND_MEMBER.len()..]
        );
        fs::write(root, swapped).unwrap();
        let option = edited.join(FIRST);
        let xml = fs::read_to_string(&option).unwrap();
        assert_eq!(
            xml.matches("<PrivilegedGetMode>true</PrivilegedGetMode>")
                .count(),
            1
        );
        fs::write(
            option,
            xml.replace(
                "<PrivilegedGetMode>true</PrivilegedGetMode>",
                "<PrivilegedGetMode>false</PrivilegedGetMode>",
            ),
        )
        .unwrap();
        ok(&config("import", &[edited.clone().into_os_string()]));
        apply();
        let actual = dir.join("actual");
        ok(&config("export", &[actual.clone().into_os_string()]));
        assert_same_tree(&edited, &actual, &["ConfigDumpInfo.xml"]);
        let image = fs::read(db.join("1Cv8.1CD")).unwrap();
        apply();
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), image);
        ok(&config("import", &[baseline.clone().into_os_string()]));
        apply();
        let restored = dir.join("restored");
        ok(&config("export", &[restored.clone().into_os_string()]));
        assert_same_tree(&baseline, &restored, &["ConfigDumpInfo.xml"]);
    }
}

#[test]
fn functional_option_programmatic_and_catalog_location_preserve_populated_rows() {
    use ibcmd_filedb::{Cell, FieldKind, FileDb, Mutation, Row, open_for_write};
    use ibcmd_restructure::service_cache::{CACHE_CF8B5E0F, DB_NAMES};
    const OPTION: &str = "FunctionalOptions/CovTemplate_FO.xml";
    let copy_tree = |from: &Path, to: &Path| {
        for (rel, bytes) in files(from) {
            let p = to.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, bytes).unwrap();
        }
    };
    for (profile, scaffold) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("fo-programmatic");
        let source = dir.join("source");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        for (path, base) in [
            ("Configuration.xml", fixtures().join(scaffold)),
            ("Languages/Русский.xml", fixtures().join(scaffold)),
            ("Catalogs/CovTemplate.xml", public.clone()),
            ("Constants/CovFlag.xml", public.clone()),
            (OPTION, public.clone()),
        ] {
            let dest = source.join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(base.join(path), dest).unwrap();
        }
        let root = source.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        fs::write(root,xml.replace("</ChildObjects>","<Catalog>CovTemplate</Catalog><Constant>CovFlag</Constant><FunctionalOption>CovTemplate_FO</FunctionalOption></ChildObjects>")).unwrap();
        let path = source.join("Constants/CovFlag.xml");
        let mut xml = fs::read_to_string(&path).unwrap();
        let start = xml.find("<Type>").unwrap();
        let end = start + xml[start..].find("</Type>").unwrap() + "</Type>".len();
        xml.replace_range(start..end,"<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>10</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>");
        fs::write(path, xml).unwrap();
        let path = source.join("Catalogs/CovTemplate.xml");
        let xml = fs::read_to_string(&path).unwrap();
        let template = fs::read_to_string(public.join("Catalogs/CovOwnedProducts.xml")).unwrap();
        let start = template.find("<Attribute uuid=").unwrap();
        let end = start + template[start..].find("</Attribute>").unwrap() + "</Attribute>".len();
        let mut attribute = template[start..end].replace("UnitOfMeasure", "StoreFlag");
        let start = attribute.find("<Type>").unwrap();
        let end = start + attribute[start..].find("</Type>").unwrap() + "</Type>".len();
        attribute.replace_range(start..end, "<Type><v8:Type>xs:boolean</v8:Type></Type>");
        fs::write(
            path,
            xml.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{attribute}</ChildObjects>"),
            ),
        )
        .unwrap();
        let db = dir.join("db");
        fs::create_dir_all(&db).unwrap();
        let platform = format!("--platform={profile}");
        let config = |target: &Path, verb: &str, args: &[std::ffi::OsString]| {
            let mut cmd = vec![
                "infobase".into(),
                "config".into(),
                verb.into(),
                db_path(target),
                platform.clone().into(),
            ];
            cmd.extend_from_slice(args);
            run_without_platform(&cmd)
        };
        let apply = |target: &Path| {
            config(
                target,
                "apply",
                &["--dynamic=disable".into(), "--force".into()],
            )
        };
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            platform.clone().into(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        ok(&config(&db, "import", &[source.into_os_string()]));
        ok(&apply(&db));

        // The retained option edit must preserve actual populated string and Boolean values.
        let mut image = FileDb::open(&db).unwrap();
        let table = |prefix: &str| {
            let matches = image
                .tables()
                .filter(|table| {
                    table
                        .name
                        .to_ascii_lowercase()
                        .strip_prefix(prefix)
                        .is_some_and(|tail| {
                            !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit())
                        })
                })
                .cloned()
                .collect::<Vec<_>>();
            assert_eq!(matches.len(), 1);
            matches.into_iter().next().unwrap()
        };
        let constant = table("_const");
        let catalog = table("_reference");
        let mut constant_rows = image.rows(&constant.name).unwrap();
        assert_eq!(constant_rows.len(), 1);
        let pos = constant
            .fields
            .iter()
            .position(|field| matches!(field.kind, FieldKind::VarString | FieldKind::FixedString))
            .unwrap();
        constant_rows[0][pos] = Cell::String("probe-text".into());
        let catalog_rows = (0..2)
            .map(|i| {
                catalog
                    .fields
                    .iter()
                    .map(|field| match field.kind {
                        FieldKind::Binary => Cell::Binary(vec![
                            if field.name.eq_ignore_ascii_case("_IDRRef") {
                                0x61 + i as u8
                            } else {
                                0
                            };
                            field.length as usize
                        ]),
                        FieldKind::RowVersion => {
                            Cell::RowVersion(ibcmd_filedb::regenerated_row_version(i).unwrap())
                        }
                        FieldKind::Bool => Cell::Bool(
                            field.name.to_ascii_lowercase().starts_with("_fld") && i == 1,
                        ),
                        FieldKind::VarString | FieldKind::FixedString => {
                            Cell::String(format!("probe-{i}"))
                        }
                        FieldKind::Numeric => Cell::Number("0".into()),
                        _ => panic!("unexpected generated Catalog field {field:?}"),
                    })
                    .collect::<Row>()
            })
            .collect::<Vec<_>>();
        drop(image);
        let held = open_for_write(&db).unwrap();
        let snapshot = held.snapshot().unwrap();
        held.mutate_at_snapshot(
            &snapshot,
            &[
                Mutation::Rows {
                    table: &constant.name,
                    rows: &constant_rows,
                },
                Mutation::Rows {
                    table: &catalog.name,
                    rows: &catalog_rows,
                },
            ],
        )
        .unwrap();
        let physical = || {
            let mut image = FileDb::open(&db).unwrap();
            for (table, expected) in [(&constant, &constant_rows), (&catalog, &catalog_rows)] {
                let actual = image.table(&table.name).unwrap();
                assert_eq!(actual.fields, table.fields);
                assert_eq!(actual.indexes, table.indexes);
                let rows = image.rows(&table.name).unwrap();
                assert_eq!(rows.len(), expected.len());
                assert!(expected.iter().all(|row| rows.contains(row)));
                // The reader verifies every index against the full live row
                // census and returns the total entries across all indexes.
                assert_eq!(
                    image.verify_table_indexes(&table.name).unwrap(),
                    rows.len() * table.indexes.len()
                );
            }
        };
        physical();
        let cache = |name: &str| {
            let mut image = FileDb::open(&db).unwrap();
            let mut parts = image
                .config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .filter(|row| row.file_name.eq_ignore_ascii_case(name))
                .collect::<Vec<_>>();
            parts.sort_by_key(|row| row.part_no);
            parts
                .into_iter()
                .flat_map(|row| row.binary)
                .collect::<Vec<_>>()
        };
        let names = cache(DB_NAMES);
        let empty = cache(CACHE_CF8B5E0F);
        let baseline = dir.join("baseline");
        ok(&config(&db, "export", &[baseline.clone().into_os_string()]));
        let visible =
            "<Content>\r\n\t\t\t\t<xr:Object>Catalog.CovTemplate</xr:Object>\r\n\t\t\t</Content>";
        let wrong = dir.join("wrong");
        copy_tree(&baseline, &wrong);
        let path = wrong.join(OPTION);
        let xml = fs::read_to_string(&path).unwrap();
        fs::write(path, xml.replace("<Content/>", visible)).unwrap();
        let refused = dir.join("refused-db");
        fs::create_dir_all(&refused).unwrap();
        fs::copy(db.join("1Cv8.1CD"), refused.join("1Cv8.1CD")).unwrap();
        ok(&config(&refused, "import", &[wrong.into_os_string()]));
        let preimage = fs::read(refused.join("1Cv8.1CD")).unwrap();
        assert!(!apply(&refused).status.success());
        assert_eq!(fs::read(refused.join("1Cv8.1CD")).unwrap(), preimage);
        let moved = dir.join("moved");
        copy_tree(&baseline, &moved);
        let path = moved.join(OPTION);
        let xml = fs::read_to_string(&path).unwrap();
        fs::write(
            path,
            xml.replace(
                "<Location>Constant.CovFlag</Location>",
                "<Location>Catalog.CovTemplate.Attribute.StoreFlag</Location>",
            )
            .replace("<Content/>", visible),
        )
        .unwrap();
        ok(&config(&db, "import", &[moved.clone().into_os_string()]));
        ok(&apply(&db));
        physical();
        assert_eq!(cache(DB_NAMES), names);
        assert_ne!(cache(CACHE_CF8B5E0F), empty);
        let out = dir.join("out");
        ok(&config(&db, "export", &[out.clone().into_os_string()]));
        assert_same_tree(&moved, &out, &["ConfigDumpInfo.xml"]);
        ok(&config(&db, "import", &[baseline.clone().into_os_string()]));
        ok(&apply(&db));
        physical();
        assert_eq!(cache(DB_NAMES), names);
        assert_eq!(cache(CACHE_CF8B5E0F), empty);
        let restored = dir.join("restored");
        ok(&config(&db, "export", &[restored.clone().into_os_string()]));
        assert_same_tree(&baseline, &restored, &["ConfigDumpInfo.xml"]);
        let bytes = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply(&db));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), bytes);
    }
}

#[test]
fn functional_option_membership_and_location_preserve_populated_boolean_stores() {
    use ibcmd_filedb::{Cell, FieldKind, FileDb, Mutation, Row, open_for_write};
    use ibcmd_restructure::service_cache::{CACHE_CF8B5E0F, DB_NAMES};
    const OPTION: &str = "FunctionalOptions/CovTemplate_FO.xml";
    const REGISTER: &str = "InformationRegisters/CovNetworkOptions.xml";
    let copy_tree = |from: &Path, to: &Path| {
        for (rel, bytes) in files(from) {
            let path = to.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    };
    for (profile, scaffold) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("fo-stores");
        let source = dir.join("source");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        for (path, base) in [
            ("Configuration.xml", fixtures().join(scaffold)),
            ("Languages/Русский.xml", fixtures().join(scaffold)),
            ("Catalogs/CovTemplate.xml", public.clone()),
            ("Constants/CovFlag.xml", public.clone()),
            (REGISTER, public.clone()),
        ] {
            let dest = source.join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(base.join(path), dest).unwrap();
        }
        let register = source.join(REGISTER);
        let mut xml = fs::read_to_string(&register).unwrap();
        let command = xml.find("<Command uuid=").unwrap();
        let end = command + xml[command..].find("</Command>").unwrap() + "</Command>".len();
        xml.replace_range(command..end, "");
        fs::write(register, xml).unwrap();
        let root = source.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        fs::write(root,xml.replacen("</ChildObjects>","<Constant>CovFlag</Constant><Catalog>CovTemplate</Catalog><InformationRegister>CovNetworkOptions</InformationRegister></ChildObjects>",1)).unwrap();
        let db = dir.join("db");
        fs::create_dir_all(&db).unwrap();
        let platform = format!("--platform={profile}");
        let config = |target: &Path, verb: &str, args: &[std::ffi::OsString]| {
            let mut cmd = vec![
                "infobase".into(),
                "config".into(),
                verb.into(),
                db_path(target),
                platform.clone().into(),
            ];
            cmd.extend_from_slice(args);
            run_without_platform(&cmd)
        };
        let apply = |target: &Path| {
            config(
                target,
                "apply",
                &["--dynamic=disable".into(), "--force".into()],
            )
        };
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            platform.clone().into(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        ok(&config(&db, "import", &[source.into_os_string()]));
        ok(&apply(&db));

        // Populate each existing Boolean store through the test-only held
        // File writer. The Location migration changes no application value.
        let mut image = FileDb::open(&db).unwrap();
        let numbered = |prefix: &str| {
            image
                .tables()
                .filter(|table| {
                    table
                        .name
                        .to_ascii_lowercase()
                        .strip_prefix(prefix)
                        .is_some_and(|tail| {
                            !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit())
                        })
                })
                .cloned()
                .collect::<Vec<_>>()
        };
        let constants = numbered("_const");
        let [constant] = constants.as_slice() else {
            panic!("one Boolean Constant expected")
        };
        let registers = numbered("_inforg");
        let [register] = registers.as_slice() else {
            panic!("one independent register expected")
        };
        let mut constant_rows = image.rows(&constant.name).unwrap();
        assert_eq!(constant_rows.len(), 1);
        let positions = constant
            .fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field.kind == FieldKind::Bool)
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        let [position] = positions.as_slice() else {
            panic!("one Boolean value field expected")
        };
        constant_rows[0][*position] = Cell::Bool(true);
        let register_rows = [("probe-one", false), ("probe-two", true)]
            .into_iter()
            .map(|(dimension, value)| {
                register
                    .fields
                    .iter()
                    .map(|field| match field.kind {
                        FieldKind::Bool => Cell::Bool(value),
                        FieldKind::VarString | FieldKind::FixedString => {
                            Cell::String(dimension.into())
                        }
                        _ => panic!("unexpected clean-room register field {field:?}"),
                    })
                    .collect::<Row>()
            })
            .collect::<Vec<_>>();
        drop(image);
        let held = open_for_write(&db).unwrap();
        let snapshot = held.snapshot().unwrap();
        held.mutate_at_snapshot(
            &snapshot,
            &[
                Mutation::Rows {
                    table: &constant.name,
                    rows: &constant_rows,
                },
                Mutation::Rows {
                    table: &register.name,
                    rows: &register_rows,
                },
            ],
        )
        .unwrap();
        let check_rows = || {
            let mut image = FileDb::open(&db).unwrap();
            for (expected, rows) in [(constant, &constant_rows), (register, &register_rows)] {
                let actual = image
                    .tables()
                    .find(|table| table.name == expected.name)
                    .unwrap();
                assert_eq!(actual.fields, expected.fields);
                assert_eq!(actual.indexes, expected.indexes);
                let values = image.rows(&expected.name).unwrap();
                assert_eq!(values.len(), rows.len());
                assert!(rows.iter().all(|row| values.contains(row)));
                assert_eq!(
                    image.verify_table_indexes(&expected.name).unwrap(),
                    rows.len()
                );
            }
        };
        let cache = |name: &str| {
            let mut image = FileDb::open(&db).unwrap();
            let mut parts = image
                .config_rows("PARAMS")
                .unwrap()
                .into_iter()
                .filter(|row| row.file_name.eq_ignore_ascii_case(name))
                .collect::<Vec<_>>();
            parts.sort_by_key(|row| row.part_no);
            parts
                .into_iter()
                .flat_map(|row| row.binary)
                .collect::<Vec<_>>()
        };
        check_rows();
        let prior_names = cache(DB_NAMES);
        let prior_cache = cache(CACHE_CF8B5E0F);
        let baseline = dir.join("baseline");
        ok(&config(&db, "export", &[baseline.clone().into_os_string()]));
        let add = dir.join("add");
        copy_tree(&baseline, &add);
        let root = add.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        let marker = "\t\t\t<Constant>CovFlag</Constant>";
        assert_eq!(xml.matches(marker).count(), 1);
        fs::write(
            root,
            xml.replacen(
                marker,
                &format!("\t\t\t<FunctionalOption>CovTemplate_FO</FunctionalOption>\r\n{marker}"),
                1,
            ),
        )
        .unwrap();
        fs::create_dir_all(add.join("FunctionalOptions")).unwrap();
        let xml = fs::read_to_string(public.join(OPTION)).unwrap();
        assert_eq!(xml.matches("<Content/>").count(), 1);
        fs::write(add.join(OPTION),xml.replacen("<Content/>","<Content>\r\n\t\t\t\t<xr:Object>Catalog.CovTemplate</xr:Object>\r\n\t\t\t</Content>",1)).unwrap();
        ok(&config(&db, "import", &[add.clone().into_os_string()]));
        ok(&apply(&db));
        check_rows();
        assert_eq!(cache(DB_NAMES), prior_names);
        assert_ne!(cache(CACHE_CF8B5E0F), prior_cache);
        let out = dir.join("added");
        ok(&config(&db, "export", &[out.clone().into_os_string()]));
        assert_same_tree(&add, &out, &["ConfigDumpInfo.xml"]);
        let moved = dir.join("moved");
        copy_tree(&out, &moved);
        let path = moved.join(OPTION);
        let xml = fs::read_to_string(&path).unwrap();
        assert_eq!(
            xml.matches("<Location>Constant.CovFlag</Location>").count(),
            1
        );
        let xml=xml.replace("<Location>Constant.CovFlag</Location>","<Location>InformationRegister.CovNetworkOptions.Resource.Enabled</Location>").replace("<xr:Object>Catalog.CovTemplate</xr:Object>","<xr:Object>Catalog.CovTemplate</xr:Object>\r\n\t\t\t\t<xr:Object>Constant.CovFlag</xr:Object>");
        fs::write(path, xml).unwrap();
        ok(&config(&db, "import", &[moved.clone().into_os_string()]));
        ok(&apply(&db));
        check_rows();
        assert_eq!(cache(DB_NAMES), prior_names);
        let moved_out = dir.join("moved-out");
        ok(&config(
            &db,
            "export",
            &[moved_out.clone().into_os_string()],
        ));
        assert_same_tree(&moved, &moved_out, &["ConfigDumpInfo.xml"]);

        let wrong = dir.join("wrong");
        copy_tree(&moved_out, &wrong);
        let path = wrong.join(OPTION);
        let xml = fs::read_to_string(&path).unwrap();
        fs::write(
            path,
            xml.replace(
                "InformationRegister.CovNetworkOptions.Resource.Enabled",
                "InformationRegister.CovNetworkOptions.Dimension.CovDimension",
            ),
        )
        .unwrap();
        let wrong_db = dir.join("wrong-db");
        fs::create_dir_all(&wrong_db).unwrap();
        fs::copy(db.join("1Cv8.1CD"), wrong_db.join("1Cv8.1CD")).unwrap();
        ok(&config(&wrong_db, "import", &[wrong.into_os_string()]));
        let preimage = fs::read(wrong_db.join("1Cv8.1CD")).unwrap();
        assert!(!apply(&wrong_db).status.success());
        assert_eq!(fs::read(wrong_db.join("1Cv8.1CD")).unwrap(), preimage);

        ok(&config(&db, "import", &[baseline.clone().into_os_string()]));
        ok(&apply(&db));
        check_rows();
        assert_eq!(cache(DB_NAMES), prior_names);
        assert_eq!(cache(CACHE_CF8B5E0F), prior_cache);
        let restored = dir.join("restored");
        ok(&config(&db, "export", &[restored.clone().into_os_string()]));
        assert_same_tree(&baseline, &restored, &["ConfigDumpInfo.xml"]);
        let preimage = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply(&db));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), preimage);
    }
}

const TEXT_TEMPLATE: &str = "CovTemplateType_TextDocument";
const TEXT_TEMPLATE_KEY: &str = "2f220d26-f128-5873-b80d-1504b1f82d59.0";

fn base_free_text_template_source(dir: &Path, platform: &str, fixture: &str) -> (PathBuf, PathBuf) {
    let source = dir.join("source");
    for (relative, bytes) in files(&fixtures().join(fixture)) {
        if relative == "ConfigDumpInfo.xml" {
            continue;
        }
        let path = source.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let configuration = source.join("Configuration.xml");
    let xml = fs::read_to_string(&configuration).unwrap();
    assert_eq!(xml.matches("</ChildObjects>").count(), 1);
    let xml = xml.replacen(
        "\t\t</ChildObjects>",
        &format!("\t\t\t<CommonTemplate>{TEXT_TEMPLATE}</CommonTemplate>\r\n\t\t</ChildObjects>"),
        1,
    );
    fs::write(&configuration, xml).unwrap();
    let descriptor = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/1c-fixtures/coverage")
        .join(platform)
        .join("combined/native/CommonTemplates")
        .join(format!("{TEXT_TEMPLATE}.xml"));
    let templates = source.join("CommonTemplates");
    let body = templates.join(TEXT_TEMPLATE).join("Ext/Template.txt");
    fs::create_dir_all(body.parent().unwrap()).unwrap();
    fs::copy(descriptor, templates.join(format!("{TEXT_TEMPLATE}.xml"))).unwrap();
    (source, body)
}

fn high_expansion_text() -> Vec<u8> {
    let mut text = vec![b'Z'; 2_430_003];
    text[..3].copy_from_slice(b"\xef\xbb\xbf");
    text
}

// Same ordinary-row cohort as authored_spreadsheet_patch_crosses_legacy_eight_mib_limit,
// in the public XML writer's shape (not expectations learned from an export).
fn large_spreadsheet_xml(edited: bool, palette: bool) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut xml = String::from(concat!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
        "<document xmlns=\"http://v8.1c.ru/8.2/data/spreadsheet\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n",
        "\t<languageSettings>\r\n\t\t<currentLanguage>ru</currentLanguage>\r\n\t\t<defaultLanguage>ru</defaultLanguage>\r\n",
        "\t\t<languageInfo>\r\n\t\t\t<id>ru</id>\r\n\t\t\t<code>Russian</code>\r\n\t\t\t<description>Russian</description>\r\n\t\t</languageInfo>\r\n\t</languageSettings>\r\n",
        "\t<columns>\r\n\t\t<size>1</size>\r\n\t</columns>\r\n",
    ));
    if palette {
        // Independently measured 8.5.1.1529 native root declares this
        // namespace even when the body contains no palette colors.
        xml = xml.replacen(
            " xmlns:style=",
            " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" xmlns:style=",
            1,
        );
    }
    let cell = "x".repeat(2048);
    for index in 0..4500 {
        let value = if index == 0 && !edited {
            "Previous cell"
        } else {
            &cell
        };
        write!(xml, "\t<rowsItem>\r\n\t\t<index>{index}</index>\r\n\t\t<row>\r\n\t\t\t<c>\r\n\t\t\t\t<c>\r\n\t\t\t\t\t<f>0</f>\r\n\t\t\t\t\t<tl>\r\n\t\t\t\t\t\t<v8:item>\r\n\t\t\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t\t\t<v8:content>{value}</v8:content>\r\n\t\t\t\t\t\t</v8:item>\r\n\t\t\t\t\t</tl>\r\n\t\t\t\t</c>\r\n\t\t\t</c>\r\n\t\t</row>\r\n\t</rowsItem>\r\n").unwrap();
    }
    xml.push_str("\t<defaultFormatIndex>1</defaultFormatIndex>\r\n\t<vgRows>0</vgRows>\r\n\t<format>\r\n\t\t<width>72</width>\r\n\t</format>\r\n</document>");
    xml.into_bytes()
}

#[test]
fn public_file_spreadsheet_import_and_export_accept_complete_large_source() {
    use ibcmd_core::source_policy::SourceOperationPolicy;
    const NAME: &str = "CovModernSpreadsheetTemplate";
    const KEY: &str = "72ddf1cf-a0a8-5901-a9bd-b11683e64a56.0";
    let relative = format!("CommonTemplates/{NAME}/Ext/Template.xml");
    // Symmetric comparison of the independently authored and read-back XML.
    // Every structural event and non-layout text value is retained.
    let xml_events = |bytes: &[u8]| {
        let mut reader = quick_xml::Reader::from_reader(bytes);
        let mut events = Vec::new();
        loop {
            use quick_xml::events::Event;
            match reader.read_event().unwrap() {
                Event::Eof => return events,
                Event::Text(text) if text.iter().all(u8::is_ascii_whitespace) => {}
                event => events.push(event.into_owned()),
            }
        }
    };
    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("large-spreadsheet-source");
        let source = dir.join("source");
        for (name, bytes) in files(&fixtures().join(fixture)) {
            if name != "ConfigDumpInfo.xml" {
                let target = source.join(name);
                fs::create_dir_all(target.parent().unwrap()).unwrap();
                fs::write(target, bytes).unwrap();
            }
        }
        let configuration = source.join("Configuration.xml");
        let root = fs::read_to_string(&configuration).unwrap();
        assert_eq!(root.matches("</ChildObjects>").count(), 1);
        fs::write(
            configuration,
            root.replacen(
                "\t\t</ChildObjects>",
                &format!("\t\t\t<CommonTemplate>{NAME}</CommonTemplate>\r\n\t\t</ChildObjects>"),
                1,
            ),
        )
        .unwrap();
        let descriptor_name = format!("CommonTemplates/{NAME}.xml");
        let descriptor = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(platform)
            .join("combined/native")
            .join(&descriptor_name);
        let body = source.join(&relative);
        fs::create_dir_all(body.parent().unwrap()).unwrap();
        fs::copy(descriptor, source.join(descriptor_name)).unwrap();
        let base = dir.join("base");
        let platform_arg: std::ffi::OsString = format!("--platform={platform}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform_arg.clone(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        let import = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(&base),
                platform_arg.clone(),
                source.clone().into_os_string(),
            ])
        };
        let apply = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&base),
                platform_arg.clone(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let verify_export = |output: &Path, expected: &[u8]| {
            let before = fs::read(base.join("1Cv8.1CD")).unwrap();
            let args = vec![
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(&base),
                platform_arg.clone(),
                output.as_os_str().to_owned(),
            ];
            ok(&run_without_platform(&args));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), before);
            let mut actual = files(output);
            assert!(actual.remove("ConfigDumpInfo.xml").is_some());
            assert!(xml_events(&actual.remove(&relative).unwrap()) == xml_events(expected));
            let mut unrelated = files(&source);
            assert!(unrelated.remove(&relative).is_some());
            assert_eq!(actual, unrelated);
        };
        let palette = platform == "8.5.1.1529";
        let baseline = large_spreadsheet_xml(false, palette);
        let edited = large_spreadsheet_xml(true, palette);
        let active_rows = || {
            ibcmd_filedb::FileDb::open(&base)
                .unwrap()
                .config_rows("CONFIG")
                .unwrap()
        };
        let mut baseline_active = None;
        for (index, expected) in [&baseline, &edited].into_iter().enumerate() {
            fs::write(&body, expected).unwrap();
            // This is the verified public command; no verification-off switch.
            ok(&import());
            let staged = ibcmd_filedb::FileDb::open(&base)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap();
            let mut rows = staged
                .iter()
                .filter(|row| row.file_name == KEY)
                .collect::<Vec<_>>();
            rows.sort_unstable_by_key(|row| row.part_no);
            assert!(!rows.is_empty());
            let packed = rows
                .iter()
                .flat_map(|row| row.binary.iter().copied())
                .collect::<Vec<_>>();
            for (part, row) in rows.iter().enumerate() {
                assert_eq!(row.part_no as usize, part);
                assert_eq!(row.data_size as usize, packed.len());
            }
            let plain =
                ibcmd_compiler::compiler::bodies::mxl_native::inflate_template_patch_with_policy(
                    &packed,
                    SourceOperationPolicy::Source,
                    &mut || Ok(()),
                )
                .unwrap();
            assert!(plain.len() > 8 * 1024 * 1024);
            assert!(plain.len() > packed.len() * 200);
            let bounded =
                ibcmd_rs::mssql_dump::try_extract_moxel_spreadsheet_xml(&packed, &BTreeMap::new())
                    .unwrap_err();
            assert_eq!(bounded.code(), "mxl.decoder.binary-container");
            verify_export(&dir.join(format!("staged-{index}")), expected);
            if index == 1 {
                // The default source export reads the effective staged view.
                // Bind the actual active CONFIG separately, including every
                // packed row/header; --db is a config save option, not export.
                assert!(
                    Some(active_rows()) == baseline_active,
                    "editing the stage changed the earlier active CONFIG"
                );
            }
            ok(&apply());
            let applied = active_rows();
            assert!(
                ibcmd_filedb::FileDb::open(&base)
                    .unwrap()
                    .config_rows("CONFIGSAVE")
                    .unwrap()
                    .is_empty(),
                "successful apply retained a stage"
            );
            let packed_parts = |rows: &[ibcmd_filedb::ConfigRow], name: &str| {
                let mut parts = rows
                    .iter()
                    .filter(|row| row.file_name == name)
                    .map(|row| (row.part_no, row.data_size, row.binary.clone()))
                    .collect::<Vec<_>>();
                parts.sort_unstable_by_key(|part| part.0);
                parts
            };
            for name in [KEY, "versions"] {
                let expected_parts = packed_parts(&staged, name);
                assert!(!expected_parts.is_empty(), "missing staged {name}");
                assert!(
                    packed_parts(&applied, name) == expected_parts,
                    "applied CONFIG differs from staged {name}"
                );
            }
            verify_export(&dir.join(format!("applied-{index}")), expected);
            if index == 0 {
                baseline_active = Some(applied);
            }
        }
    }
}

fn add_text_fixture_module(source: &Path, platform: &str) {
    let module_name = "ФайловаяБазаПроверка";
    let configuration = source.join("Configuration.xml");
    let xml = fs::read_to_string(&configuration).unwrap();
    let xml = xml.replacen(
        "<Language>Русский</Language>",
        &format!(
            "<Language>Русский</Language>\r\n\t\t\t<CommonModule>{module_name}</CommonModule>"
        ),
        1,
    );
    fs::write(configuration, xml).unwrap();
    for (relative, mut bytes) in files(&fixtures().join("tiny-source")) {
        if !relative.starts_with("CommonModules/") {
            continue;
        }
        if platform.starts_with("8.3.") && relative.ends_with(".xml") {
            bytes = String::from_utf8(bytes)
                .unwrap()
                .replace("version=\"2.21\"", "version=\"2.20\"")
                .replace(
                    " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                    "",
                )
                .into_bytes();
        }
        let path = source.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

#[test]
fn direct_cf_load_retains_large_main_template_and_edits_both_source_routes() {
    use ibcmd_cf::preamble::{
        PreambleMode, SemanticPreamble, SemanticPreambleEntry, write_format16_archive,
    };
    use ibcmd_v8::{
        format::Revision,
        reader::StreamingReader,
        writer::{Format16Document, Format16Element, Format16Payload},
    };
    use sha2::{Digest, Sha256};
    type PackedRows = BTreeMap<String, (Vec<u8>, Option<Vec<u8>>)>;
    let check_index = |tree: &Path, cf: &Path, rows: &PackedRows| {
        let sidecar = fs::read_to_string(tree.join(".ibcmd/index.tsv")).unwrap();
        let hash = format!("{:x}", Sha256::digest(fs::read(cf).unwrap()));
        assert_eq!(sidecar.lines().nth(1).unwrap(), format!("base\t{hash}"));
        let mut versions = BTreeMap::new();
        for line in sidecar.lines().filter(|line| line.starts_with("version\t")) {
            let fields = line.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 3);
            assert!(
                versions
                    .insert(fields[1].to_owned(), fields[2].to_owned())
                    .is_none()
            );
        }
        let expected = ibcmd_rs::mssql_dump::stored_config_versions(
            &rows
                .iter()
                .map(|(name, (_, bytes))| (name.clone(), bytes.clone().unwrap_or_default()))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(versions, expected);
        assert_eq!(
            versions.keys().collect::<BTreeSet<_>>(),
            rows.keys()
                .filter(|name| !["root", "version", "versions"].contains(&name.as_str()))
                .collect()
        );
        versions
    };
    const MODULE_KEY: &str = "6d1c2a0e-1cd0-4f00-9a00-000000000001.0";
    let module_relative = Path::new("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl");
    let body_relative = Path::new("CommonTemplates")
        .join(TEXT_TEMPLATE)
        .join("Ext/Template.txt");
    let packed = |path: &Path| {
        let mut reader = StreamingReader::open_default(fs::File::open(path).unwrap()).unwrap();
        let revision = reader.index().revision;
        let entries = (0..reader.index().entries.len())
            .map(|i| {
                (
                    reader.index().entries[i].name.clone(),
                    (
                        reader.read_entry_header(i).unwrap(),
                        reader.read_entry_data_checked(i, &mut || Ok(())).unwrap(),
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>();
        (revision, reader.index().storage_version, entries)
    };
    for (platform, fixture, revision) in [
        ("8.3.27.2214", "empty-xml-8.3.27", Revision::Format15),
        ("8.5.1.1529", "empty-xml-8.5.1", Revision::Format15),
        ("8.5.1.1529", "empty-xml-8.5.1", Revision::Format16),
    ] {
        let dir = scratch("direct-cf-load-large-main");
        let (source, body) = base_free_text_template_source(&dir, platform, fixture);
        add_text_fixture_module(&source, platform);
        let large = high_expansion_text();
        fs::write(body, &large).unwrap();
        let platform_arg: std::ffi::OsString = format!("--platform={platform}").into();
        let initial = dir.join("initial.cf");
        ok(&run_without_platform(&[
            "cf".into(),
            "bootstrap".into(),
            source.as_os_str().to_owned(),
            initial.as_os_str().to_owned(),
            "--base-free".into(),
            platform_arg.clone(),
        ]));
        let base = if revision == Revision::Format16 {
            // Same native-format logical packed rows in a generated paged carrier.
            let (_, storage_version, rows) = packed(&initial);
            let elements = rows
                .values()
                .map(|(header, data)| {
                    Format16Element::preserved(
                        header.clone(),
                        data.as_deref().map(Format16Payload::from_bytes),
                    )
                })
                .collect();
            let path = dir.join("paged.cf");
            let preamble = SemanticPreamble::new(
                storage_version,
                ["root", "version", "versions"]
                    .into_iter()
                    .map(|name| SemanticPreambleEntry::new(name, None))
                    .collect(),
            );
            write_format16_archive(
                &mut fs::File::create(&path).unwrap(),
                &PreambleMode::generate(preamble),
                &mut Format16Document::new(storage_version, elements),
            )
            .unwrap();
            path
        } else {
            initial
        };
        let base_bytes = fs::read(&base).unwrap();
        let (base_revision, _, before) = packed(&base);
        assert_eq!(base_revision, revision);
        let indexed = revision == Revision::Format16;
        let export = |input: &Path, output: &Path| {
            let mut args = vec![
                "cf".into(),
                "export".into(),
                input.as_os_str().to_owned(),
                output.as_os_str().to_owned(),
                platform_arg.clone(),
            ];
            if indexed {
                args.push("--index".into());
            }
            run_without_platform(&args)
        };
        let load = |input: &Path, tree: &Path, output: &Path| {
            run_without_platform(&[
                "cf".into(),
                "load".into(),
                tree.as_os_str().to_owned(),
                output.as_os_str().to_owned(),
                "--base".into(),
                input.as_os_str().to_owned(),
                platform_arg.clone(),
            ])
        };
        let edited = dir.join("edited");
        ok(&export(&base, &edited));
        let original_versions = indexed.then(|| check_index(&edited, &base, &before));
        assert_eq!(fs::read(edited.join(&body_relative)).unwrap(), large);
        let module = edited.join(module_relative);
        let mut text = fs::read(&module).unwrap();
        text.extend_from_slice(b"\r\n// changed independently of the large template\r\n");
        fs::write(&module, &text).unwrap();
        if indexed {
            let index = edited.join(".ibcmd/index.tsv");
            let old_index = fs::read(&index).unwrap();
            let blocker = edited.join(".ibcmd/index.tsv.new");
            fs::create_dir(&blocker).unwrap();
            let refused = dir.join("index-refused.cf");
            assert!(!load(&base, &edited, &refused).status.success());
            assert!(
                !refused.exists(),
                "a failed Source index refresh must not publish the new archive"
            );
            assert_eq!(fs::read(&index).unwrap(), old_index);
            assert!(blocker.is_dir());
            fs::remove_dir(blocker).unwrap();
        }
        let patched_module = dir.join("module.cf");
        let module_load = load(&base, &edited, &patched_module);
        ok(&module_load);
        let module_report: serde_json::Value = serde_json::from_slice(&module_load.stdout).unwrap();
        assert_eq!(
            module_report["base_export"],
            if indexed { "index" } else { "full" }
        );
        let (module_revision, _, after_module) = packed(&patched_module);
        assert_eq!(module_revision, revision);
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            after_module.keys().collect::<Vec<_>>()
        );
        let changed_rows = |a: &PackedRows, b: &PackedRows| {
            a.iter()
                .filter_map(|(key, row)| (b.get(key) != Some(row)).then_some(key.clone()))
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(
            changed_rows(&before, &after_module),
            BTreeSet::from([MODULE_KEY.to_owned(), "versions".into()])
        );
        let module_versions = original_versions.map(|old| {
            let current = check_index(&edited, &patched_module, &after_module);
            assert_ne!(old[MODULE_KEY], current[MODULE_KEY]);
            assert_eq!(old[TEXT_TEMPLATE_KEY], current[TEXT_TEMPLATE_KEY]);
            current
        });
        let exported_module = dir.join("exported-module");
        ok(&export(&patched_module, &exported_module));
        assert_same_tree(
            &edited,
            &exported_module,
            &["ConfigDumpInfo.xml", ".ibcmd/index.tsv"],
        );
        let mut changed = large.clone();
        changed[100_000] = b'Y';
        fs::write(exported_module.join(&body_relative), &changed).unwrap();
        let patched_template = dir.join("template.cf");
        let module_bytes = fs::read(&patched_module).unwrap();
        ok(&load(&patched_module, &exported_module, &patched_template));
        let (template_revision, _, after_template) = packed(&patched_template);
        assert_eq!(template_revision, revision);
        assert_eq!(
            after_module.keys().collect::<Vec<_>>(),
            after_template.keys().collect::<Vec<_>>()
        );
        assert_eq!(
            changed_rows(&after_module, &after_template),
            BTreeSet::from([TEXT_TEMPLATE_KEY.to_owned(), "versions".into()])
        );
        if let Some(old) = module_versions {
            let current = check_index(&exported_module, &patched_template, &after_template);
            assert_eq!(old[MODULE_KEY], current[MODULE_KEY]);
            assert_ne!(old[TEXT_TEMPLATE_KEY], current[TEXT_TEMPLATE_KEY]);
        }
        let exported_template = dir.join("exported-template");
        ok(&export(&patched_template, &exported_template));
        assert_same_tree(
            &exported_module,
            &exported_template,
            &["ConfigDumpInfo.xml", ".ibcmd/index.tsv"],
        );
        assert_eq!(
            fs::read(exported_template.join(&body_relative)).unwrap(),
            changed
        );
        assert_eq!(
            fs::read(exported_template.join(module_relative)).unwrap(),
            text
        );

        let sentinel = dir.join("sentinel.cf");
        fs::write(&sentinel, b"do not replace").unwrap();
        assert!(!load(&base, &edited, &sentinel).status.success());
        assert_eq!(fs::read(&sentinel).unwrap(), b"do not replace");
        let invalid = dir.join("invalid.cf");
        fs::write(edited.join("Configuration.xml"), b"<broken").unwrap();
        assert!(!load(&base, &edited, &invalid).status.success());
        assert!(!invalid.exists());
        assert_eq!(fs::read(&base).unwrap(), base_bytes);
        assert_eq!(fs::read(&patched_module).unwrap(), module_bytes);
    }
}

fn assert_template_stage(physical: &[ibcmd_filedb::ConfigRow], expected: &[u8]) {
    let mut rows = physical
        .iter()
        .filter(|row| row.file_name == TEXT_TEMPLATE_KEY)
        .collect::<Vec<_>>();
    assert!(!rows.is_empty());
    rows.sort_unstable_by_key(|row| row.part_no);
    let packed = rows
        .iter()
        .flat_map(|row| row.binary.iter().copied())
        .collect::<Vec<_>>();
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.part_no as usize, index);
        assert_eq!(row.data_size as usize, packed.len());
    }
    assert_eq!(ibcmd_module_blob::inflate_raw(&packed).unwrap(), expected);
}

#[test]
fn base_free_file_import_accepts_complete_high_expansion_text() {
    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("base-free-high-expansion");
        let (source, body) = base_free_text_template_source(&dir, platform, fixture);
        let base = dir.join("base");
        let platform_arg: std::ffi::OsString = format!("--platform={platform}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform_arg.clone(),
            "--create-database".into(),
        ]));
        let import = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(&base),
                platform_arg.clone(),
                source.clone().into_os_string(),
            ])
        };
        let small = b"\xef\xbb\xbfValid text template\r\n";
        fs::write(&body, small).unwrap();
        ok(&import());
        assert_template_stage(
            &ibcmd_filedb::FileDb::open(&base)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap(),
            small,
        );
        let large = high_expansion_text();
        fs::write(&body, &large).unwrap();
        ok(&import());
        assert_template_stage(
            &ibcmd_filedb::FileDb::open(&base)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap(),
            &large,
        );

        let before = fs::read(base.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&base);
        let backup_before = fs::read(&backup).unwrap();
        let broken = source.join("CommonTemplates/Broken.xml");
        fs::write(&broken, b"<invalid").unwrap();
        assert!(!import().status.success());
        assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), before);
        assert_eq!(fs::read(&backup).unwrap(), backup_before);
        assert_eq!(fs::read(&body).unwrap(), large);
        fs::remove_file(broken).unwrap();

        let apply = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&base),
                platform_arg.clone(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        ok(&apply());
        let mut applied = ibcmd_filedb::FileDb::open(&base).unwrap();
        assert_template_stage(&applied.config_rows("CONFIG").unwrap(), &large);
        assert!(applied.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(applied);
        let output = dir.join("exported");
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "export".into(),
            db_path(&base),
            platform_arg.clone(),
            output.clone().into_os_string(),
        ]));
        assert_eq!(
            fs::read(output.join(format!("CommonTemplates/{TEXT_TEMPLATE}/Ext/Template.txt")))
                .unwrap(),
            large
        );
        let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
    }
}

#[test]
fn own_file_configuration_localized_text_crosses_legacy_scalar_quota() {
    const TEXT_PROPERTIES: [(&str, &str); 4] = [
        ("BriefInformation", "brief control"),
        ("Copyright", "copyright control"),
        ("VendorInformationAddress", "vendor address control"),
        (
            "ConfigurationInformationAddress",
            "configuration address control",
        ),
    ];
    const SCALAR_PROPERTIES: [(&str, &str, &str); 3] = [
        (
            "Vendor",
            "\"Vendor\" &amp; Поставщик",
            "\"Vendor\" & Поставщик",
        ),
        ("Version", "2.0.1", "2.0.1"),
        (
            "UpdateCatalogAddress",
            "https://example.invalid/catalog?a=1&amp;b=2",
            "https://example.invalid/catalog?a=1&b=2",
        ),
    ];
    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("configuration-large-text");
        let source = dir.join("source");
        for (relative, bytes) in files(&fixtures().join(fixture)) {
            if relative == "ConfigDumpInfo.xml" {
                continue;
            }
            let path = source.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let descriptor = source.join("Configuration.xml");
        let template = fs::read_to_string(&descriptor).unwrap();
        assert_eq!(template.matches("<DetailedInformation/>").count(), 1);
        let write_value = |index: usize, suffix: &str| {
            let value = format!("{}\"{suffix}\" & текст", "q".repeat(1_048_576));
            let escaped = value.replace('&', "&amp;");
            let mut xml = if index == 0 {
                template.replacen("<DetailedInformation/>", &format!("<DetailedInformation>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>{escaped}</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</DetailedInformation>"), 1)
            } else {
                // An existing-source edit starts from the canonical export,
                // not an unrelated formatting rewrite of the root XML.
                let prior = fs::read_to_string(&descriptor).unwrap();
                assert_eq!(prior.matches("source-root-first-revision").count(), 1);
                prior.replacen("source-root-first-revision", suffix, 1)
            };
            if index == 1 {
                for (name, text, _) in SCALAR_PROPERTIES {
                    let marker = format!("<{name}/>");
                    assert_eq!(xml.matches(&marker).count(), 1);
                    xml = xml.replacen(&marker, &format!("<{name}>{text}</{name}>"), 1);
                }
                for (name, text) in TEXT_PROPERTIES {
                    let marker = format!("<{name}/>");
                    assert_eq!(xml.matches(&marker).count(), 1);
                    xml = xml.replacen(&marker, &format!("<{name}>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>{text}</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</{name}>"), 1);
                }
            }
            fs::write(&descriptor, xml).unwrap();
            value
        };
        let base = dir.join("base");
        let platform_arg: std::ffi::OsString = format!("--platform={platform}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform_arg.clone(),
            "--create-database".into(),
        ]));
        let import = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(&base),
                platform_arg.clone(),
                source.clone().into_os_string(),
            ])
        };
        let apply = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&base),
                platform_arg.clone(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let snapshot = || {
            let mut db = ibcmd_filedb::FileDb::open(&base).unwrap();
            let names = db
                .tables()
                .map(|table| table.name.clone())
                .filter(|name| {
                    !matches!(name.as_str(), "CONFIG" | "CONFIGSAVE" | "PARAMS" | "FILES")
                })
                .collect::<Vec<_>>();
            let data = names
                .into_iter()
                .map(|name| {
                    let rows = db.rows(&name).unwrap();
                    (name, rows)
                })
                .collect::<BTreeMap<_, _>>();
            let catalog =
                ibcmd_filedb::catalog_from_image(fs::read(base.join("1Cv8.1CD")).unwrap()).unwrap();
            (
                db.config_rows("CONFIG").unwrap(),
                db.config_rows("PARAMS").unwrap(),
                data,
                catalog,
            )
        };
        // Re-edit the same large root after publication rather than proving
        // only bootstrap intake. No native executables are discoverable.
        for (index, suffix) in ["source-root-first-revision", "source-root-second-revision"]
            .into_iter()
            .enumerate()
        {
            let expected = write_value(index, suffix);
            let original = fs::read(&descriptor).unwrap();
            let before = (index == 1).then(snapshot);
            ok(&import());
            let stage = if let Some((active, params, data, catalog)) = &before {
                let staged = snapshot();
                assert_eq!(&staged.0, active);
                assert_eq!(&staged.1, params);
                assert_eq!(&staged.2, data);
                // The stage may grow the ConfigSave physical image but must
                // not change any application records or definitions.
                assert_eq!(&staged.3, catalog);
                Some(
                    ibcmd_filedb::FileDb::open(&base)
                        .unwrap()
                        .config_rows("CONFIGSAVE")
                        .unwrap(),
                )
            } else {
                None
            };
            ok(&apply());
            let output = dir.join(format!("export-{index}"));
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(&base),
                platform_arg.clone(),
                output.clone().into_os_string(),
            ]));
            let xml = ibcmd_metadata_blob::xml::MetadataXml::parse(
                &fs::read(output.join("Configuration.xml")).unwrap(),
            )
            .unwrap();
            let item = xml
                .object()
                .unwrap()
                .path(&["Properties", "DetailedInformation", "item"])
                .unwrap();
            assert_eq!(item.child_text("lang"), Some("ru"));
            assert_eq!(item.child_text("content"), Some(expected.as_str()));
            if index == 1 {
                for (name, _, expected) in SCALAR_PROPERTIES {
                    assert_eq!(
                        xml.object()
                            .unwrap()
                            .child("Properties")
                            .unwrap()
                            .child_text(name),
                        Some(expected)
                    );
                }
                for (name, text) in TEXT_PROPERTIES {
                    assert_eq!(
                        xml.object()
                            .unwrap()
                            .path(&["Properties", name, "item"])
                            .unwrap()
                            .child_text("content"),
                        Some(text)
                    );
                }
                assert_same_tree(&source, &output, &["ConfigDumpInfo.xml"]);
            }
            if let Some((active, params, data, catalog)) = before {
                let after = snapshot();
                assert_module_only_service_epoch(&params, &after.1);
                assert_eq!(after.2, data);
                assert_eq!(after.3, catalog);
                let uuid = xml.object().unwrap().attr("uuid").unwrap();
                for previous in active.iter().filter(|row| {
                    !row.file_name.eq_ignore_ascii_case(uuid)
                        && !row.file_name.eq_ignore_ascii_case("versions")
                }) {
                    let current = after
                        .0
                        .iter()
                        .find(|row| {
                            row.file_name == previous.file_name && row.part_no == previous.part_no
                        })
                        .unwrap();
                    assert_eq!(
                        current.binary, previous.binary,
                        "unrelated active part {}",
                        previous.file_name
                    );
                }
                let stage = stage.unwrap();
                let staged_root = stage
                    .iter()
                    .filter(|row| row.file_name.eq_ignore_ascii_case(uuid))
                    .collect::<Vec<_>>();
                assert!(!staged_root.is_empty());
                for row in staged_root {
                    assert_eq!(
                        after
                            .0
                            .iter()
                            .find(|current| current.file_name == row.file_name
                                && current.part_no == row.part_no),
                        Some(row)
                    );
                }
                assert!(
                    ibcmd_filedb::FileDb::open(&base)
                        .unwrap()
                        .config_rows("CONFIGSAVE")
                        .unwrap()
                        .is_empty()
                );
            }
            assert_eq!(fs::read(&descriptor).unwrap(), original);
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&apply());
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
            if index == 0 {
                for (relative, bytes) in files(&output) {
                    if relative == "ConfigDumpInfo.xml" {
                        continue;
                    }
                    let path = source.join(relative);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, bytes).unwrap();
                }
            }
        }
        let valid = fs::read_to_string(&descriptor).unwrap();
        let malformed = valid.replacen("</DetailedInformation>", "<v8:item><v8:lang>ru</v8:lang><v8:content>duplicate</v8:content></v8:item></DetailedInformation>", 1);
        assert_ne!(valid, malformed);
        fs::write(&descriptor, malformed).unwrap();
        let image = fs::read(base.join("1Cv8.1CD")).unwrap();
        let backup = ibcmd_filedb::backup_file(&base);
        let previous_backup = fs::read(&backup).unwrap();
        assert!(!import().status.success());
        assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), image);
        assert_eq!(fs::read(&backup).unwrap(), previous_backup);
    }
}

#[test]
fn existing_file_import_accepts_complete_high_expansion_text() {
    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-high-expansion");
        let (source, body) = base_free_text_template_source(&dir, platform, fixture);
        let base = dir.join("base");
        let platform_arg: std::ffi::OsString = format!("--platform={platform}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform_arg.clone(),
            "--create-database".into(),
        ]));
        let import = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(&base),
                platform_arg.clone(),
                source.clone().into_os_string(),
            ])
        };
        let apply = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&base),
                platform_arg.clone(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        fs::write(&body, b"\xef\xbb\xbfValid text template\r\n").unwrap();
        ok(&import());
        ok(&apply());
        let mut large = high_expansion_text();
        for (generation, byte) in [b'Z', b'Y'].into_iter().enumerate() {
            large[3..].fill(byte);
            fs::write(&body, &large).unwrap();
            ok(&import());
            assert_template_stage(
                &ibcmd_filedb::FileDb::open(&base)
                    .unwrap()
                    .config_rows("CONFIGSAVE")
                    .unwrap(),
                &large,
            );
            let before = fs::read(base.join("1Cv8.1CD")).unwrap();
            let backup = ibcmd_filedb::backup_file(&base);
            let backup_before = fs::read(&backup).unwrap();
            let broken = source.join("CommonTemplates/Broken.xml");
            fs::write(&broken, b"<invalid").unwrap();
            assert!(!import().status.success());
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), before);
            assert_eq!(fs::read(&backup).unwrap(), backup_before);
            assert_eq!(fs::read(&body).unwrap(), large);
            fs::remove_file(broken).unwrap();
            ok(&apply());
            let mut applied = ibcmd_filedb::FileDb::open(&base).unwrap();
            assert_template_stage(&applied.config_rows("CONFIG").unwrap(), &large);
            assert!(applied.config_rows("CONFIGSAVE").unwrap().is_empty());
            drop(applied);
            let output = dir.join(format!("exported-{generation}"));
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(&base),
                platform_arg.clone(),
                output.clone().into_os_string(),
            ]));
            assert_eq!(
                fs::read(output.join(format!("CommonTemplates/{TEXT_TEMPLATE}/Ext/Template.txt")))
                    .unwrap(),
                large,
            );
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&apply());
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn existing_file_module_edit_retains_high_expansion_template() {
    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-module-over-large-base");
        let (source, body) = base_free_text_template_source(&dir, platform, fixture);
        // Reuse the clean-room native module descriptor, adapting only XML dialect.
        let module_name = "ФайловаяБазаПроверка";
        let configuration = source.join("Configuration.xml");
        let xml = fs::read_to_string(&configuration).unwrap();
        let xml = xml.replacen(
            "<Language>Русский</Language>",
            &format!(
                "<Language>Русский</Language>\r\n\t\t\t<CommonModule>{module_name}</CommonModule>"
            ),
            1,
        );
        fs::write(configuration, xml).unwrap();
        for (relative, mut bytes) in files(&fixtures().join("tiny-source")) {
            if !relative.starts_with("CommonModules/") {
                continue;
            }
            if platform.starts_with("8.3.") && relative.ends_with(".xml") {
                bytes = String::from_utf8(bytes)
                    .unwrap()
                    .replace("version=\"2.21\"", "version=\"2.20\"")
                    .replace(
                        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                        "",
                    )
                    .into_bytes();
            }
            let path = source.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let large = high_expansion_text();
        fs::write(&body, &large).unwrap();
        let base = dir.join("base");
        let platform_arg: std::ffi::OsString = format!("--platform={platform}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform_arg.clone(),
            "--create-database".into(),
        ]));
        let import = |tree: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(&base),
                platform_arg.clone(),
                tree.as_os_str().to_owned(),
            ])
        };
        let apply = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&base),
                platform_arg.clone(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let export = |target: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(&base),
                platform_arg.clone(),
                target.as_os_str().to_owned(),
            ])
        };
        ok(&import(&source));
        ok(&apply());
        let edited = dir.join("edited");
        ok(&export(&edited));
        let module_relative = format!("CommonModules/{module_name}/Ext/Module.bsl");
        let module = edited.join(&module_relative);
        assert!(module.is_file());
        let before_module = fs::read(&module).unwrap();
        let mut text = before_module;
        text.extend_from_slice(b"\r\n// changed independently of the large template\r\n");
        fs::write(&module, &text).unwrap();
        ok(&import(&edited));
        assert_template_stage(
            &ibcmd_filedb::FileDb::open(&base)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap(),
            &large,
        );
        ok(&apply());
        let output = dir.join("exported");
        ok(&export(&output));
        assert_eq!(fs::read(output.join(&module_relative)).unwrap(), text);
        assert_eq!(
            fs::read(output.join(format!("CommonTemplates/{TEXT_TEMPLATE}/Ext/Template.txt")))
                .unwrap(),
            large
        );
        let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
    }
}

fn assert_bulk_template_stage(report: &Output, expected: &[u8]) -> PathBuf {
    ok(report);
    let report: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    let prepare = report["scripts"][0].as_str().unwrap();
    assert!(prepare.ends_with("_bulk_prepare.sql"));
    let path = PathBuf::from(prepare.replace("_bulk_prepare.sql", "_bulk_rows.bcp"));
    let bytes = fs::read(&path).unwrap();
    let mut at = 0;
    let take = |at: &mut usize, len: usize| {
        let slice = &bytes[*at..*at + len];
        *at += len;
        slice
    };
    let mut parts = Vec::new();
    let mut declared = None;
    while at < bytes.len() {
        let name_len = u16::from_le_bytes(take(&mut at, 2).try_into().unwrap()) as usize;
        let units = take(&mut at, name_len)
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        take(&mut at, 1); // requires existing Config row
        let size = i64::from_le_bytes(take(&mut at, 8).try_into().unwrap());
        let part = i32::from_le_bytes(take(&mut at, 4).try_into().unwrap());
        let len = i64::from_le_bytes(take(&mut at, 8).try_into().unwrap());
        let packed = take(&mut at, usize::try_from(len).unwrap());
        if String::from_utf16(&units).unwrap() == TEXT_TEMPLATE_KEY {
            assert_eq!(*declared.get_or_insert(size), size);
            parts.push((part, packed));
        }
    }
    parts.sort_unstable_by_key(|(part, _)| *part);
    for (index, (part, _)) in parts.iter().enumerate() {
        assert_eq!(usize::try_from(*part).unwrap(), index);
    }
    let packed = parts
        .into_iter()
        .flat_map(|(_, bytes)| bytes.iter().copied())
        .collect::<Vec<_>>();
    assert_eq!(declared.unwrap(), packed.len() as i64);
    assert_eq!(ibcmd_module_blob::inflate_raw(&packed).unwrap(), expected);
    path
}

#[test]
fn base_free_mssql_stage_accepts_complete_high_expansion_text() {
    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("base-free-mssql-high-expansion");
        let (source, body) = base_free_text_template_source(&dir, platform, fixture);
        let stage = |script: &Path| {
            run_without_platform(&[
                "mssql-stage-source-objects".into(),
                "--database=ibcmd_rs_b23_generated".into(),
                format!("--platform={platform}").into(),
                "--source-root".into(),
                source.clone().into_os_string(),
                "--base-free".into(),
                "--script-only".into(),
                "--verify".into(),
                "--replace-config-save".into(),
                "--allow-non-lab".into(),
                "--script-output".into(),
                script.as_os_str().into(),
            ])
        };
        let small = b"\xef\xbb\xbfValid text template\r\n";
        fs::write(&body, small).unwrap();
        assert_bulk_template_stage(&stage(&dir.join("small.sql")), small);
        let large = high_expansion_text();
        fs::write(&body, &large).unwrap();
        let path = assert_bulk_template_stage(&stage(&dir.join("large.sql")), &large);
        let before = fs::read(&path).unwrap();
        let broken = source.join("CommonTemplates/Broken.xml");
        fs::write(&broken, b"<invalid").unwrap();
        assert!(!stage(&dir.join("large.sql")).status.success());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert_eq!(fs::read(&body).unwrap(), large);
    }
}

#[test]
fn first_file_apply_writes_gc_markers_only_for_the_native_physical_publication_path() {
    use ibcmd_filedb::FileDb;
    for (profile, empty) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        for (kind, collection, name, physical) in [
            ("", "", "", false),
            (
                "ExternalDataSource",
                "ExternalDataSources",
                "CovTemplate",
                true,
            ),
            ("WebSocketClient", "WebSocketClients", "CovTemplate", false),
            (
                "WebSocketClient",
                "WebSocketClients",
                "CovPredefined_true",
                true,
            ),
        ] {
            let scratch = scratch("initial-cas-gc");
            let source = scratch.join("source");
            fs::create_dir_all(source.join("Languages")).unwrap();
            let fixture = fixtures().join(empty);
            let mut root = fs::read_to_string(fixture.join("Configuration.xml")).unwrap();
            if !kind.is_empty() {
                assert_eq!(root.matches("</ChildObjects>").count(), 1);
                root = root.replace(
                    "</ChildObjects>",
                    &format!("<{kind}>{name}</{kind}></ChildObjects>"),
                );
                fs::create_dir_all(source.join(collection)).unwrap();
                let descriptor = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/1c-fixtures/coverage/{profile}/combined/native/{collection}/{name}.xml"));
                fs::copy(descriptor, source.join(format!("{collection}/{name}.xml"))).unwrap();
            }
            fs::write(source.join("Configuration.xml"), root).unwrap();
            fs::copy(
                fixture.join("Languages/Русский.xml"),
                source.join("Languages/Русский.xml"),
            )
            .unwrap();
            let db = scratch.join("db");
            let platform = format!("--platform={profile}");
            let import = format!("--import={}", source.display());
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                db_path(&db),
                platform.clone().into(),
                "--create-database".into(),
                "--locale=ru_RU".into(),
                import.into(),
                "--apply".into(),
                "--force".into(),
            ]));
            let mut reader = FileDb::open(&db).unwrap();
            let rows = reader.config_rows("FILES").unwrap();
            let cas = rows
                .iter()
                .find(|row| row.file_name.eq_ignore_ascii_case("CAS_GC_Info"));
            let extd = rows.iter().find(|row| {
                row.file_name
                    .eq_ignore_ascii_case("extd_props_cached/gc.mrk")
            });
            assert_eq!(
                cas.is_some(),
                physical,
                "{profile}/{kind}/{name}: CAS marker"
            );
            assert_eq!(
                extd.is_some(),
                physical,
                "{profile}/{kind}/{name}: cached extension marker"
            );
            if let (Some(cas), Some(extd)) = (cas, extd) {
                assert_eq!(cas.creation, cas.modified);
                assert_eq!(cas.modified, extd.modified);
                assert_eq!(extd.creation, extd.modified);
                assert_eq!(cas.attributes, 0);
                assert_eq!(extd.attributes, 0);
                assert_eq!(cas.part_no, 0);
                assert_eq!(extd.part_no, 0);
                assert_eq!(cas.binary.len(), 21);
                assert_eq!(extd.binary.len(), 9);
                let clock = cas
                    .modified
                    .0
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>();
                assert_eq!(cas.binary, format!("\u{feff}{{0,{clock}}}").as_bytes());
                assert_eq!(extd.binary[0], 0x11);
                let ticks = ibcmd_restructure::initial::InitialDateTime::from_bcd(cas.modified.0)
                    .unwrap()
                    .native_local_ticks()
                    .unwrap();
                assert_eq!(&extd.binary[1..], &ticks.to_le_bytes());
            }
            drop(reader);
            let before = fs::read(db.join("1Cv8.1CD")).unwrap();
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&db),
                platform.into(),
                "--dynamic=disable".into(),
                "--force".into(),
            ]));
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
        }
    }
}

#[test]
fn create_import_or_load_and_apply_use_the_own_file_executor() {
    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1150", "tiny-source"),
    ] {
        let dir = scratch("create-and-apply");
        let first = dir.join("imported");
        let second = dir.join("loaded");
        let report = dir.join("create.json");
        let cf = dir.join("active.cf");
        let platform_arg = std::ffi::OsString::from(format!("--platform={platform}"));
        let mut import_arg = std::ffi::OsString::from("--import=");
        import_arg.push(fixtures().join(fixture));
        let mut report_arg = std::ffi::OsString::from("--report=");
        report_arg.push(&report);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&first),
            platform_arg.clone(),
            "--create-database".into(),
            import_arg,
            "--apply".into(),
            report_arg,
        ]));
        let created: serde_json::Value =
            serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
        assert_eq!(created["ok"], true);
        assert_eq!(created["operation"], "infobase create");
        assert_eq!(created["create"]["database_created"], true);
        assert_eq!(created["apply"]["nothing_to_apply"], false);
        let mut db = ibcmd_filedb::FileDb::open(&first).unwrap();
        assert!(!db.config_rows("CONFIG").unwrap().is_empty());
        assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(db);
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "save".into(),
            db_path(&first),
            platform_arg.clone(),
            "--db".into(),
            cf.clone().into_os_string(),
        ]));
        let mut load_arg = std::ffi::OsString::from("--load=");
        load_arg.push(&cf);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&second),
            platform_arg.clone(),
            "--create-database".into(),
            load_arg,
            "--apply".into(),
        ]));
        let mut exports = Vec::new();
        for (tag, base) in [("first", &first), ("second", &second)] {
            let out = dir.join(tag);
            ok(&run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(base),
                platform_arg.clone(),
                out.clone().into_os_string(),
            ]));
            exports.push(files(&out));
        }
        assert_eq!(exports[0], exports[1]);
        let before = fs::read(second.join("1Cv8.1CD")).unwrap();
        ok(&run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "apply".into(),
            db_path(&second),
            platform_arg,
            "--dynamic=disable".into(),
        ]));
        assert_eq!(fs::read(second.join("1Cv8.1CD")).unwrap(), before);
    }
}

#[test]
fn combined_apply_keeps_an_explicit_file_target_and_never_writes_its_sibling() {
    for sibling in [false, true] {
        let dir = scratch("create-apply-explicit-file");
        let custom = dir.join("custom.1CD");
        let standard = dir.join("1Cv8.1CD");
        let mut import_arg = std::ffi::OsString::from("--import=");
        import_arg.push(fixtures().join("tiny-source"));
        if sibling {
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                db_path(&dir),
                "--platform=8.5.1.1150".into(),
                "--create-database".into(),
                import_arg.clone(),
            ]));
        }
        let before = sibling.then(|| fs::read(&standard).unwrap());
        let before_backup =
            sibling.then(|| fs::read(ibcmd_filedb::backup_file(&standard)).unwrap());
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&custom),
            "--platform=8.5.1.1150".into(),
            "--create-database".into(),
            import_arg,
            "--apply".into(),
        ]));
        let mut created = ibcmd_filedb::FileDb::open(&custom).unwrap();
        assert!(!created.config_rows("CONFIG").unwrap().is_empty());
        assert!(created.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(created);
        if let Some(before) = before {
            assert_eq!(fs::read(&standard).unwrap(), before);
            assert_eq!(
                fs::read(ibcmd_filedb::backup_file(&standard)).unwrap(),
                before_backup.unwrap()
            );
        } else {
            assert!(!standard.exists());
        }
    }
}

#[test]
fn own_file_first_apply_publishes_service_state_and_repeat_is_read_only() {
    let dir = scratch("own-apply");
    let db = dir.join("own-base");
    let platform = std::ffi::OsString::from("--platform=8.5.1.1150");
    let dbarg = db_path(&db);
    ok(&run_without_platform(&[
        "infobase".into(),
        "create".into(),
        dbarg.clone(),
        platform.clone(),
        "--locale=en_US".into(),
        "--create-database".into(),
    ]));
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "import".into(),
        dbarg.clone(),
        platform.clone(),
        fixtures().join("tiny-source").into_os_string(),
    ]));
    let report = dir.join("apply.json");
    let mut reportarg = std::ffi::OsString::from("--report=");
    reportarg.push(&report);
    let args = vec![
        "infobase".into(),
        "config".into(),
        "apply".into(),
        dbarg.clone(),
        platform.clone(),
        "--dynamic=disable".into(),
        reportarg,
    ];
    ok(&run_without_platform(&args));
    let report: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    assert_eq!(report["ok"], true);
    let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
    assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
    assert!(!stored.config_rows("CONFIG").unwrap().is_empty());
    let params = stored.config_rows("PARAMS").unwrap();
    assert_eq!(
        params
            .iter()
            .filter(|row| row.file_name.ends_with(".si"))
            .count(),
        16
    );
    assert!(params.iter().any(|row| row.file_name == "siVersions"));
    drop(stored);
    let reference_dir = dir.join("reference");
    fs::create_dir(&reference_dir).unwrap();
    let reference = infobase(&reference_dir, "tiny");
    let expected = ibcmd_filedb::FileDb::open(&reference)
        .unwrap()
        .config_rows("PARAMS")
        .unwrap();
    let windows_reference = infobase(&reference_dir, "default-button");
    let windows_params = ibcmd_filedb::FileDb::open(&windows_reference)
        .unwrap()
        .config_rows("PARAMS")
        .unwrap();
    let inflate = |bytes: &[u8]| {
        let mut plain = Vec::new();
        flate2::read::DeflateDecoder::new(bytes)
            .read_to_end(&mut plain)
            .unwrap();
        plain
    };
    let type_sets = "fe8acd6a-22c9-4b5a-aeae-232a1c8324cb.si";
    let generated_types = "2203278d-ef4f-4f68-98f1-feb257d53ecc.si";
    // The retained Linux tiny and Windows default-button references use
    // different outer TypeSets orders. Both have the same empty generated
    // type graph: CommonModule and CommonForm add no generated types.
    // Compare the Windows byte order explicitly; retain the independent
    // Linux membership comparison without claiming its byte parity.
    for rows in [&params, &expected, &windows_params] {
        let row = rows
            .iter()
            .find(|row| row.file_name == generated_types)
            .unwrap();
        let index = ibcmd_config_apply::restructure::caches::type_index::TypeIndex::parse(
            &inflate(&row.binary),
        )
        .unwrap();
        assert!(
            index
                .sections
                .iter()
                .all(|section| section.entries.is_empty())
        );
    }
    for actual in params.iter().filter(|row| row.file_name.ends_with(".si")) {
        let linux = expected
            .iter()
            .find(|row| row.file_name == actual.file_name)
            .unwrap();
        let expected = if actual.file_name == type_sets {
            let windows = windows_params
                .iter()
                .find(|row| row.file_name == type_sets)
                .unwrap();
            let mut linux_sets =
                ibcmd_config_apply::restructure::caches::type_sets::TypeSets::parse(&inflate(
                    &linux.binary,
                ))
                .unwrap()
                .sets;
            let mut windows_sets =
                ibcmd_config_apply::restructure::caches::type_sets::TypeSets::parse(&inflate(
                    &windows.binary,
                ))
                .unwrap()
                .sets;
            assert_ne!(inflate(&linux.binary), inflate(&windows.binary));
            linux_sets.sort_by(|left, right| left.0.cmp(&right.0));
            windows_sets.sort_by(|left, right| left.0.cmp(&right.0));
            assert_eq!(
                linux_sets, windows_sets,
                "Linux/Windows TypeSets membership"
            );
            windows
        } else {
            linux
        };
        assert_eq!(
            inflate(&actual.binary),
            inflate(&expected.binary),
            "{} service payload",
            actual.file_name
        );
    }
    let out = dir.join("own-export");
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "export".into(),
        dbarg,
        platform,
        out.clone().into_os_string(),
    ]));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
    ok(&run_without_platform(&args));
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
}

/// Ordinary publication renews the complete sixteen-cache epoch, even when
/// only a CommonModule body changes. Check the native wire contract without
/// accepting a change to a single cache payload or unrelated Params row.
fn assert_module_only_service_epoch(
    before: &[ibcmd_filedb::ConfigRow],
    after: &[ibcmd_filedb::ConfigRow],
) {
    use ibcmd_restructure::{
        brace::parse_row_strict,
        service_cache::{CACHE_ORDER, SI_VERSIONS},
    };
    use uuid::Uuid;

    let version_row = |rows: &[ibcmd_filedb::ConfigRow]| {
        let matches = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.file_name.eq_ignore_ascii_case(SI_VERSIONS))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let [index] = matches.as_slice() else {
            panic!("expected exactly one complete service-version map");
        };
        *index
    };
    let old_map = &before[version_row(before)];
    let new_map = &after[version_row(after)];
    let parse_epoch = |bytes: &[u8]| {
        let root = parse_row_strict(bytes).unwrap();
        let [format, count, pairs @ ..] = root.as_list().unwrap() else {
            panic!("missing service-version map header");
        };
        assert_eq!(format.as_atom(), Some("0"));
        assert_eq!(
            count.as_atom().unwrap().parse::<usize>().unwrap(),
            CACHE_ORDER.len()
        );
        assert_eq!(pairs.len(), CACHE_ORDER.len() * 2);
        let values = pairs
            .chunks_exact(2)
            .map(|pair| {
                (
                    pair[0].as_str().unwrap().to_owned(),
                    pair[1].as_atom().unwrap().to_owned(),
                )
            })
            .collect::<Vec<_>>();
        let names = values
            .iter()
            .map(|(name, _)| name.to_ascii_lowercase())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            names,
            CACHE_ORDER.iter().map(|name| (*name).to_owned()).collect()
        );
        let ids = values
            .iter()
            .map(|(_, value)| {
                assert_eq!(value.len(), uuid::fmt::Hyphenated::LENGTH);
                Uuid::parse_str(value).unwrap()
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(ids.len(), CACHE_ORDER.len());
        assert!(!ids.contains(&Uuid::nil()));
        (values, ids)
    };
    let (old_pairs, old_ids) = parse_epoch(&old_map.binary);
    let (new_pairs, new_ids) = parse_epoch(&new_map.binary);
    assert!(
        old_ids.is_disjoint(&new_ids),
        "all sixteen native epoch identities must be fresh"
    );
    // The entire native map retains its order, names and non-GUID bytes.
    let mut expected = String::from_utf8(old_map.binary.clone()).unwrap();
    for ((old_name, old_id), (new_name, new_id)) in old_pairs.iter().zip(&new_pairs) {
        assert_eq!(old_name, new_name);
        assert_eq!(expected.matches(old_id).count(), 1);
        expected = expected.replace(old_id, new_id);
    }
    assert_eq!(expected.as_bytes(), new_map.binary);
    assert_eq!(new_map.creation, old_map.creation);
    assert!(new_map.modified > old_map.modified);

    assert_eq!(before.len(), after.len());
    let mut seen = BTreeSet::new();
    for (old, new) in before.iter().zip(after) {
        assert_eq!((&old.file_name, old.part_no), (&new.file_name, new.part_no));
        if old.file_name.eq_ignore_ascii_case(SI_VERSIONS) {
            assert_eq!(new.part_no, 0);
            assert_eq!(new.data_size, new.binary.len() as u64);
            assert_eq!(new.data_size, old.data_size);
            assert_eq!(new.attributes, old.attributes);
        } else if CACHE_ORDER
            .iter()
            .any(|name| old.file_name.eq_ignore_ascii_case(name))
        {
            seen.insert(old.file_name.to_ascii_lowercase());
            assert_eq!(new.creation, new_map.modified, "{} creation", old.file_name);
            assert!(
                new.creation > old.creation,
                "{} creation renewed",
                old.file_name
            );
            assert_eq!(
                new.modified, new_map.modified,
                "{} modification",
                old.file_name
            );
            assert!(
                new.modified > old.modified,
                "{} modification renewed",
                old.file_name
            );
            assert_eq!(
                new.attributes, old.attributes,
                "{} attributes",
                old.file_name
            );
            assert_eq!(new.data_size, old.data_size, "{} size", old.file_name);
            assert_eq!(
                new.binary, old.binary,
                "{} unchanged packed payload",
                old.file_name
            );
        } else {
            assert_eq!(new, old, "{} unrelated Params", old.file_name);
        }
    }
    assert_eq!(
        seen,
        CACHE_ORDER.iter().map(|name| (*name).to_owned()).collect()
    );
}

#[test]
fn own_file_module_change_roundtrips_on_both_profiles_without_platform_tools() {
    for version in ["8.3.27.2214", "8.5.1.1150"] {
        let dir = scratch("own-module-change");
        let db = dir.join("base");
        let dbarg = db_path(&db);
        let platform = std::ffi::OsString::from(format!("--platform={version}"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platform.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        let source = dir.join("source");
        let for_profile = |path: &str, content: Vec<u8>| {
            if version.starts_with("8.3.") && path.ends_with(".xml") {
                String::from_utf8(content)
                    .unwrap()
                    .replace("version=\"2.21\"", "version=\"2.20\"")
                    .replace(
                        " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                        "",
                    )
                    .into_bytes()
            } else {
                content
            }
        };
        let mut input = files(&fixtures().join("tiny-source"));
        if version.starts_with("8.3.") {
            input.retain(|path, _| path.starts_with("CommonModules/"));
            input.extend(files(&fixtures().join("empty-xml-8.3.27")));
            input.remove("ConfigDumpInfo.xml");
            let configuration = input.get_mut("Configuration.xml").unwrap();
            *configuration = String::from_utf8(configuration.clone())
                .unwrap()
                .replace(
                    "<Language>Русский</Language>",
                    "<Language>Русский</Language>\r\n\t\t\t<CommonModule>ФайловаяБазаПроверка</CommonModule>",
                )
                .into_bytes();
        }
        for (path, content) in input {
            let content = for_profile(&path, content);
            let target = source.join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, content).unwrap();
        }
        let import = vec![
            "infobase".into(),
            "config".into(),
            "import".into(),
            dbarg.clone(),
            platform.clone(),
            source.clone().into_os_string(),
        ];
        let apply = vec![
            "infobase".into(),
            "config".into(),
            "apply".into(),
            dbarg.clone(),
            platform.clone(),
            "--dynamic=disable".into(),
        ];
        ok(&run_without_platform(&import));
        ok(&run_without_platform(&apply));
        let baseline = dir.join("before-export");
        let export = |out: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                dbarg.clone(),
                platform.clone(),
                out.to_owned().into_os_string(),
            ])
        };
        ok(&export(&baseline));
        if version.starts_with("8.5.") {
            assert_same_tree(
                &fixtures().join("tiny-xml"),
                &baseline,
                &["ConfigDumpInfo.xml"],
            );
        }
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        let params = stored.config_rows("PARAMS").unwrap();
        let schema = stored.rows("DBSCHEMA").unwrap();
        let schema_storage = stored.rows("SCHEMASTORAGE").unwrap();
        drop(stored);
        let (path, content) = files(&source)
            .into_iter()
            .find(|(path, _)| path.ends_with("/Module.bsl"))
            .unwrap();
        let text = String::from_utf8(content).unwrap();
        let changed = text.replace("Возврат 42;", "Возврат 43;");
        assert_ne!(text, changed);
        fs::write(source.join(&path), changed.as_bytes()).unwrap();
        ok(&run_without_platform(&import));
        // File timestamps resolve whole seconds. If this fast module-only
        // stage shares the preceding publication tick, wait for the next
        // tick so the integration can prove the headers really renew.
        let previous_clock = params
            .iter()
            .find(|row| {
                row.file_name
                    .eq_ignore_ascii_case(ibcmd_restructure::service_cache::SI_VERSIONS)
            })
            .unwrap()
            .modified;
        if ibcmd_filedb::Timestamp::now_utc() <= previous_clock {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&run_without_platform(&apply));
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);
        let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
        assert!(stored.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert_module_only_service_epoch(&params, &stored.config_rows("PARAMS").unwrap());
        assert_eq!(stored.rows("DBSCHEMA").unwrap(), schema);
        assert_eq!(stored.rows("SCHEMASTORAGE").unwrap(), schema_storage);
        drop(stored);
        let out = dir.join("export");
        ok(&export(&out));
        let mut expected = files(&baseline);
        let baseline_module = expected.get_mut(&path).unwrap();
        *baseline_module = String::from_utf8(baseline_module.clone())
            .unwrap()
            .replace("Возврат 42;", "Возврат 43;")
            .into_bytes();
        expected.remove("ConfigDumpInfo.xml");
        let mut actual = files(&out);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, expected, "{version} modified XML tree");
        let applied = fs::read(db.join("1Cv8.1CD")).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        ok(&run_without_platform(&apply));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), applied);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
    }
}

#[test]
fn own_file_existing_enum_value_order_roundtrip() {
    use ibcmd_filedb::{Cell, FileDb, Mutation, TableDefinition};
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    use ibcmd_restructure::service_cache::{DB_NAMES, DB_NAMES_VERSION, rows};
    use ibcmd_xml::config_dump_info::ConfigDumpInfo;
    const ENUM: &str = "Enums/CovTemplate.xml";
    let write = |root: &Path, relative: &str, content: &[u8]| {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    };
    for (profile, empty) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-enum-order");
        let db = dir.join("db");
        let platform = std::ffi::OsString::from(format!("--platform={profile}"));
        let mut data = std::ffi::OsString::from("--data=");
        data.push(dir.join("data"));
        let run = |mut args: Vec<std::ffi::OsString>| {
            args.extend([db_path(&db), platform.clone(), data.clone()]);
            run_without_platform(&args)
        };
        let import = |path: &Path| {
            run(vec![
                "infobase".into(),
                "config".into(),
                "import".into(),
                path.as_os_str().into(),
            ])
        };
        let apply = || {
            run(vec![
                "infobase".into(),
                "config".into(),
                "apply".into(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let export = |path: &Path| {
            run(vec![
                "infobase".into(),
                "config".into(),
                "export".into(),
                path.as_os_str().into(),
            ])
        };
        let source = dir.join("source");
        let empty = fixtures().join(empty);
        let root = fs::read_to_string(empty.join("Configuration.xml")).unwrap();
        write(
            &source,
            "Configuration.xml",
            root.replace("</ChildObjects>", "<Enum>CovTemplate</Enum></ChildObjects>")
                .as_bytes(),
        );
        for (name, bytes) in files(&empty.join("Languages")) {
            write(&source, &format!("Languages/{name}"), &bytes);
        }
        let public = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/1c-fixtures/coverage/{profile}/combined/native"
        ));
        let template = fs::read_to_string(public.join(ENUM)).unwrap();
        let mut values = String::new();
        for (name, id) in [("Третий", 3_u128), ("Первый", 1), ("Второй", 2)] {
            values.push_str(&format!("<EnumValue uuid=\"{}\"><Properties><Name>{name}</Name><Synonym/><Comment/>{}</Properties></EnumValue>",uuid::Uuid::from_u128(0xee0+id),if profile.starts_with("8.5") {"<Color>pal:Red</Color>"} else {""}));
        }
        assert_eq!(template.matches("<ChildObjects/>").count(), 1);
        write(
            &source,
            ENUM,
            template
                .replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>{values}</ChildObjects>"),
                )
                .as_bytes(),
        );
        ok(&run(vec![
            "infobase".into(),
            "create".into(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        ok(&import(&source));
        ok(&apply());
        let baseline = dir.join("baseline");
        ok(&export(&baseline));
        let mut initial = files(&baseline);
        initial.remove("ConfigDumpInfo.xml");
        let xml = std::str::from_utf8(&initial[ENUM]).unwrap();
        let positions: Vec<_> = xml
            .match_indices("<EnumValue uuid=\"")
            .map(|(at, _)| at)
            .collect();
        assert_eq!(positions.len(), 3);
        let end =
            positions[2] + xml[positions[2]..].find("</EnumValue>").unwrap() + "</EnumValue>".len();
        let ranges: Vec<_> = positions
            .iter()
            .map(|&at| at..at + xml[at..].find("</EnumValue>").unwrap() + "</EnumValue>".len())
            .collect();
        let gap = &xml[ranges[0].end..ranges[1].start];
        assert_eq!(gap, &xml[ranges[1].end..ranges[2].start]);
        let reordered = format!(
            "{}{}{gap}{}{gap}{}{}",
            &xml[..positions[0]],
            &xml[ranges[1].clone()],
            &xml[ranges[2].clone()],
            &xml[ranges[0].clone()],
            &xml[end..]
        );
        let edited = dir.join("edited");
        let mut expected = initial.clone();
        expected.insert(ENUM.into(), reordered.into_bytes());
        for (name, bytes) in &expected {
            write(&edited, name, bytes);
        }
        let mut reader = FileDb::open(&db).unwrap();
        let tables: Vec<_> = reader
            .tables()
            .filter(|table| table.name.to_ascii_lowercase().starts_with("_enum"))
            .map(|table| table.name.clone())
            .collect();
        assert_eq!(tables.len(), 1);
        let table = &tables[0];
        let unrelated = |reader: &mut FileDb| {
            let definitions = reader
                .tables()
                .filter(|t| {
                    t.name != *table
                        && !matches!(
                            t.name.as_str(),
                            "CONFIG" | "CONFIGSAVE" | "PARAMS" | "FILES"
                        )
                })
                .map(|t| TableDefinition {
                    name: t.name.clone(),
                    fields: t.fields.clone(),
                    indexes: t.indexes.clone(),
                })
                .collect::<Vec<_>>();
            definitions
                .into_iter()
                .map(|definition| {
                    let data = reader.rows(&definition.name).unwrap();
                    let indexes = reader.verify_table_indexes(&definition.name).unwrap();
                    (definition.name.clone(), (definition, data, indexes))
                })
                .collect::<BTreeMap<_, _>>()
        };
        let identities = |root: &Path| {
            let mut dump =
                ConfigDumpInfo::parse(&fs::read(root.join("ConfigDumpInfo.xml")).unwrap()).unwrap();
            for entry in &mut dump.entries {
                entry.config_version.clear();
                entry.children.sort_by(|a, b| a.id.cmp(&b.id));
            }
            dump.entries.sort_by(|a, b| a.id.cmp(&b.id));
            dump
        };
        let ordered = |reader: &mut FileDb| {
            let mut data = reader.rows(table).unwrap();
            data.sort_by_key(|row| match &row[1] {
                Cell::Number(n) => n.parse::<u64>().unwrap(),
                other => panic!("unexpected ordinal {other:?}"),
            });
            data
        };
        let before = ordered(&mut reader);
        assert_eq!(before.len(), 3);
        reader.verify_table_indexes(table).unwrap();
        let cache = |reader: &mut FileDb| {
            let rows = reader.config_rows("PARAMS").unwrap();
            [rows::REGISTRY, rows::XDTO, DB_NAMES, DB_NAMES_VERSION].map(|name| {
                let part = rows
                    .iter()
                    .find(|r| r.file_name.eq_ignore_ascii_case(name))
                    .unwrap();
                if matches!(name, rows::REGISTRY | rows::XDTO) {
                    inflate_complete_row(&part.binary).unwrap()
                } else {
                    part.binary.clone()
                }
            })
        };
        let old_cache = cache(&mut reader);
        let old_unrelated = unrelated(&mut reader);
        drop(reader);
        ok(&import(&edited));
        // One clean-room generated row with a valid physical layout but a
        // different ordinal must reject publication before replacing either
        // the database or the recovery file.
        let mut stale = before.clone();
        stale[0][1] = Cell::Number("10".into());
        let replace = |data: &[ibcmd_filedb::Row]| {
            ibcmd_filedb::open_for_write(&db)
                .unwrap()
                .mutate(&[Mutation::Rows { table, rows: data }])
                .unwrap();
        };
        replace(&stale);
        let rejected_file = fs::read(db.join("1Cv8.1CD")).unwrap();
        let rejected_backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        let rejected = apply();
        assert!(!rejected.status.success());
        assert!(
            String::from_utf8_lossy(&rejected.stderr).contains("complete active preimage"),
            "{}",
            String::from_utf8_lossy(&rejected.stderr)
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), rejected_file);
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            rejected_backup
        );
        replace(&before);
        let staged_image = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        let recovery_file = ibcmd_filedb::backup_file(&db);
        assert_eq!(fs::read(&recovery_file).unwrap(), staged_image);
        // Restore the exact transactional backup into a separate disposable
        // File database and replay its retained stage using our own CLI.
        let recovery_dir = scratch("enum-order-recovery");
        let restored = recovery_dir.join("restored-db");
        fs::create_dir(&restored).unwrap();
        fs::copy(&recovery_file, restored.join("1Cv8.1CD")).unwrap();
        let mut restored_reader = FileDb::open(&restored).unwrap();
        assert_eq!(ordered(&mut restored_reader), before);
        assert_eq!(cache(&mut restored_reader), old_cache);
        assert_eq!(unrelated(&mut restored_reader), old_unrelated);
        assert!(
            !restored_reader
                .config_rows("CONFIGSAVE")
                .unwrap()
                .is_empty()
        );
        drop(restored_reader);
        let mut restore_data = std::ffi::OsString::from("--data=");
        restore_data.push(recovery_dir.join("restored-data"));
        let run_restored = |mut args: Vec<std::ffi::OsString>| {
            args.extend([db_path(&restored), platform.clone(), restore_data.clone()]);
            run_without_platform(&args)
        };
        ok(&run_restored(vec![
            "infobase".into(),
            "config".into(),
            "apply".into(),
            "--dynamic=disable".into(),
            "--force".into(),
        ]));
        let restored_export = recovery_dir.join("restored-export");
        ok(&run_restored(vec![
            "infobase".into(),
            "config".into(),
            "export".into(),
            restored_export.as_os_str().into(),
        ]));
        let mut recovered_tree = files(&restored_export);
        recovered_tree.remove("ConfigDumpInfo.xml");
        assert_eq!(recovered_tree, expected);
        assert_eq!(identities(&restored_export), identities(&baseline));
        let recovered_scratch = recovery_dir.0.clone();
        drop(recovery_dir);
        assert!(
            !recovered_scratch.exists(),
            "{profile}: recovery scratch cleanup failed"
        );
        let after = dir.join("reordered");
        ok(&export(&after));
        let mut actual = files(&after);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, expected);
        assert_eq!(identities(&after), identities(&baseline));
        let mut reader = FileDb::open(&db).unwrap();
        let changed = ordered(&mut reader);
        for (index, old_index) in [1_usize, 2, 0].into_iter().enumerate() {
            assert_eq!(changed[index][0], before[old_index][0]);
            assert_eq!(changed[index][1], before[index][1]);
        }
        reader.verify_table_indexes(table).unwrap();
        let next_cache = cache(&mut reader);
        assert_ne!(next_cache[0], old_cache[0]);
        assert_ne!(next_cache[1], old_cache[1]);
        assert_eq!(next_cache[2..], old_cache[2..]);
        assert_eq!(unrelated(&mut reader), old_unrelated);
        drop(reader);
        ok(&import(&baseline));
        ok(&apply());
        let inverse = dir.join("inverse");
        ok(&export(&inverse));
        let mut actual = files(&inverse);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, initial);
        assert_eq!(identities(&inverse), identities(&baseline));
        let mut reader = FileDb::open(&db).unwrap();
        assert_eq!(ordered(&mut reader), before);
        assert_eq!(cache(&mut reader), old_cache);
        assert_eq!(unrelated(&mut reader), old_unrelated);
        reader.verify_table_indexes(table).unwrap();
        drop(reader);
        let before_repeat = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before_repeat);
        // Add a fresh value between retained values and permute their order.
        // Verify complete generated rows, source, caches and transactional
        // backup; no second initial database or full typical configuration.
        let added_id = uuid::Uuid::from_u128(0xee4);
        let added = xml[ranges[0].clone()]
            .replace(
                &uuid::Uuid::from_u128(0xee3).to_string(),
                &added_id.to_string(),
            )
            .replace("Третий", "Четвертый");
        let addition = format!(
            "{}{}{gap}{added}{gap}{}{gap}{}{}",
            &xml[..positions[0]],
            &xml[ranges[1].clone()],
            &xml[ranges[2].clone()],
            &xml[ranges[0].clone()],
            &xml[end..]
        );
        let added_source = dir.join("added-source");
        let mut target = initial.clone();
        target.insert(ENUM.into(), addition.into_bytes());
        for (name, bytes) in &target {
            write(&added_source, name, bytes);
        }
        ok(&import(&added_source));
        let staged = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), staged);
        let added_export = dir.join("added-export");
        ok(&export(&added_export));
        let mut actual = files(&added_export);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, target);
        let mut reader = FileDb::open(&db).unwrap();
        let values = ordered(&mut reader);
        assert_eq!(values.len(), 4);
        let reference = ibcmd_restructure::initial::reference_storage_bytes(added_id.as_bytes());
        assert_eq!(
            values[1],
            vec![Cell::Binary(reference.to_vec()), Cell::Number("1".into())]
        );
        for (at, old) in [(0, 1), (2, 2), (3, 0)] {
            assert_eq!(values[at][0], before[old][0]);
        }
        reader.verify_table_indexes(table).unwrap();
        assert_eq!(unrelated(&mut reader), old_unrelated);
        let next_cache = cache(&mut reader);
        assert_ne!(next_cache[0], old_cache[0]);
        assert_ne!(next_cache[1], old_cache[1]);
        assert_eq!(next_cache[2..], old_cache[2..]);
        drop(reader);
        let addition_recovery = scratch("enum-addition-recovery");
        let restored_db = addition_recovery.join("restored-db");
        fs::create_dir(&restored_db).unwrap();
        fs::copy(ibcmd_filedb::backup_file(&db), restored_db.join("1Cv8.1CD")).unwrap();
        let mut restored = FileDb::open(&restored_db).unwrap();
        assert_eq!(ordered(&mut restored), before);
        assert_eq!(cache(&mut restored), old_cache);
        assert_eq!(unrelated(&mut restored), old_unrelated);
        assert!(!restored.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(restored);
        let restore_path = addition_recovery.0.clone();
        drop(addition_recovery);
        assert!(!restore_path.exists());
        let added_image = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), added_image);
        let own = dir.0.clone();
        drop(dir);
        assert!(!own.exists(), "{profile}: enum case cleanup failed");
    }
}

#[test]
fn own_file_existing_enum_reduction_migrates_typed_references() {
    use ibcmd_filedb::{Cell, FileDb, Mutation};
    use ibcmd_restructure::{
        initial::reference_storage_bytes,
        names::DbNames,
        service_cache::{CONSTANT_TABLE_KIND, DB_NAMES, ENUM_KIND},
    };
    use uuid::Uuid;
    const ENUM: &str = "Enums/CovTemplate.xml";

    let write = |root: &Path, name: &str, bytes: &[u8]| {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    };
    let clone_descriptor = |template: &str, old: &str, new: &str, seed: u128| {
        let doc =
            ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(template.as_bytes())
                .unwrap();
        let object = doc.object().unwrap();
        let id = Uuid::from_u128(seed);
        let mut xml = template
            .replace(object.attr("uuid").unwrap(), &id.to_string())
            .replace(old, new);
        for (index, node) in object
            .child("InternalInfo")
            .unwrap()
            .children
            .iter()
            .flat_map(|generated| generated.children.iter())
            .enumerate()
        {
            xml = xml.replace(
                &node.text,
                &Uuid::from_u128(seed + index as u128 + 1).to_string(),
            );
        }
        (id, xml)
    };
    for (profile, empty) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-enum-reduction");
        let db = dir.join("db");
        let source = dir.join("source");
        let platform = std::ffi::OsString::from(format!("--platform={profile}"));
        let mut data = std::ffi::OsString::from("--data=");
        data.push(dir.join("data"));
        let run = |mut args: Vec<std::ffi::OsString>| {
            args.extend([db_path(&db), platform.clone(), data.clone()]);
            run_without_platform(&args)
        };
        let import = |path: &Path| {
            run(vec![
                "infobase".into(),
                "config".into(),
                "import".into(),
                path.as_os_str().into(),
            ])
        };
        let apply = || {
            run(vec![
                "infobase".into(),
                "config".into(),
                "apply".into(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let export = |path: &Path| {
            run(vec![
                "infobase".into(),
                "config".into(),
                "export".into(),
                path.as_os_str().into(),
            ])
        };
        let empty = fixtures().join(empty);
        for (name, bytes) in files(&empty.join("Languages")) {
            write(&source, &format!("Languages/{name}"), &bytes);
        }
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/1c-fixtures/coverage/{profile}/combined/native"
        ));
        let template = fs::read_to_string(fixture.join(ENUM)).unwrap();
        let (enum_id, first) = clone_descriptor(&template, "CovTemplate", "CovTemplate", 0xae100);
        let removed = Uuid::from_u128(0x0db19af6_13f2_49e8_9ada_e5df56b40201);
        let retained = Uuid::from_u128(0x0db19af6_13f2_49e8_9ada_e5df56b40202);
        let other = Uuid::from_u128(0x0db19af6_13f2_49e8_9ada_e5df56b40203);
        let value = |name: &str, id: Uuid| {
            format!(
                "<EnumValue uuid=\"{id}\"><Properties><Name>{name}</Name><Synonym/><Comment/>{}</Properties></EnumValue>",
                if profile.starts_with("8.5") {
                    "<Color>pal:Red</Color>"
                } else {
                    ""
                }
            )
        };
        let first = first.replace(
            "<ChildObjects/>",
            &format!(
                "<ChildObjects>{}{}</ChildObjects>",
                value("Removed", removed),
                value("Retained", retained)
            ),
        );
        write(&source, ENUM, first.as_bytes());
        let (other_enum, second) = clone_descriptor(&template, "CovTemplate", "OtherEnum", 0xae200);
        write(
            &source,
            "Enums/OtherEnum.xml",
            second
                .replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>{}</ChildObjects>", value("Other", other)),
                )
                .as_bytes(),
        );
        let constant = fs::read_to_string(fixture.join("Constants/CovFlag.xml")).unwrap();
        let single = "<v8:Type>cfg:EnumRef.CovTemplate</v8:Type>";
        let union = format!("{single}<v8:Type>xs:boolean</v8:Type>");
        let multi = format!("{single}<v8:Type>cfg:EnumRef.OtherEnum</v8:Type>");
        let variants = [
            ("Simple", single),
            ("Union", union.as_str()),
            ("Multiple", multi.as_str()),
            ("Keep", single),
            ("OtherType", multi.as_str()),
            ("Scalar", union.as_str()),
        ];
        let mut children = String::from("<Enum>CovTemplate</Enum><Enum>OtherEnum</Enum>");
        let mut constants = Vec::new();
        for (index, (name, ty)) in variants.iter().enumerate() {
            let (id, mut xml) =
                clone_descriptor(&constant, "CovFlag", name, 0xae300 + index as u128 * 0x100);
            let start = xml.find("<Type>").unwrap();
            let end = start + xml[start..].find("</Type>").unwrap() + 7;
            xml.replace_range(start..end, &format!("<Type>{ty}</Type>"));
            write(&source, &format!("Constants/{name}.xml"), xml.as_bytes());
            children.push_str(&format!("<Constant>{name}</Constant>"));
            constants.push((*name, id));
        }
        let root = fs::read_to_string(empty.join("Configuration.xml")).unwrap();
        write(
            &source,
            "Configuration.xml",
            root.replace("</ChildObjects>", &format!("{children}</ChildObjects>"))
                .as_bytes(),
        );
        ok(&run(vec![
            "infobase".into(),
            "create".into(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        ok(&import(&source));
        ok(&apply());
        let mut reader = FileDb::open(&db).unwrap();
        let mut ledger = reader
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|r| r.file_name.eq_ignore_ascii_case(DB_NAMES))
            .collect::<Vec<_>>();
        ledger.sort_by_key(|r| r.part_no);
        let names = DbNames::parse_row(
            &ledger
                .into_iter()
                .flat_map(|r| r.binary)
                .collect::<Vec<_>>(),
        )
        .unwrap();
        let enum_num =
            u32::try_from(names.number_of(&enum_id.to_string(), ENUM_KIND).unwrap()).unwrap();
        let other_num =
            u32::try_from(names.number_of(&other_enum.to_string(), ENUM_KIND).unwrap()).unwrap();
        let physical_names = reader
            .tables()
            .map(|table| table.name.clone())
            .collect::<Vec<_>>();
        let table_name = |kind: &str, id: Uuid| {
            let logical = format!(
                "_{}{}",
                kind,
                names.number_of(&id.to_string(), kind).unwrap()
            );
            physical_names
                .iter()
                .find(|name| name.eq_ignore_ascii_case(&logical))
                .unwrap_or_else(|| panic!("missing {logical}: {physical_names:?}"))
                .clone()
        };
        let mut seeded = BTreeMap::new();
        let mut expected = BTreeMap::new();
        for (name, id) in constants {
            let table = table_name(CONSTANT_TABLE_KIND, id);
            let fields = reader.table(&table).unwrap().fields.clone();
            let mut records = reader.rows(&table).unwrap();
            assert_eq!(records.len(), 1);
            for (at, field) in fields.iter().enumerate() {
                let field_name = field.name.to_ascii_uppercase();
                if field_name.ends_with("_TYPE") {
                    records[0][at] = Cell::Binary(vec![if name == "Scalar" { 2 } else { 7 }]);
                } else if field_name.ends_with("RTREF") {
                    records[0][at] = Cell::Binary(
                        if name == "OtherType" {
                            other_num
                        } else {
                            enum_num
                        }
                        .to_be_bytes()
                        .to_vec(),
                    );
                } else if field_name.ends_with("RREF") && !field_name.ends_with("TREF") {
                    let value = match name {
                        "Keep" => retained,
                        "OtherType" => other,
                        "Scalar" => Uuid::nil(),
                        _ => removed,
                    };
                    records[0][at] =
                        Cell::Binary(reference_storage_bytes(value.as_bytes()).to_vec());
                } else if field_name.ends_with("_L") && name == "Scalar" {
                    records[0][at] = Cell::Bool(true);
                }
            }
            let mut after = records.clone();
            if matches!(name, "Simple" | "Union" | "Multiple") {
                for (at, field) in fields.iter().enumerate() {
                    let field_name = field.name.to_ascii_uppercase();
                    if field_name.ends_with("_TYPE") {
                        after[0][at] = Cell::Binary(vec![1]);
                    } else if field_name.ends_with("RTREF") {
                        after[0][at] = Cell::Binary(vec![0; 4]);
                    } else if field_name.ends_with("RREF") {
                        after[0][at] = Cell::Binary(vec![0; 16]);
                    }
                }
            }
            seeded.insert(table.clone(), records);
            expected.insert(table, after);
        }
        drop(reader);
        let mutations = seeded
            .iter()
            .map(|(table, records)| Mutation::Rows {
                table,
                rows: records,
            })
            .collect::<Vec<_>>();
        ibcmd_filedb::open_for_write(&db)
            .unwrap()
            .mutate(&mutations)
            .unwrap();
        let baseline = dir.join("baseline");
        ok(&export(&baseline));
        let mut target = files(&baseline);
        target.remove("ConfigDumpInfo.xml");
        let cf = dir.join("baseline.cf");
        ok(&run(vec![
            "infobase".into(),
            "config".into(),
            "save".into(),
            cf.as_os_str().into(),
        ]));
        let cf_xml = dir.join("cf-xml");
        ok(&run_without_platform(&[
            "cf".into(),
            "export".into(),
            cf.as_os_str().into(),
            cf_xml.as_os_str().into(),
            platform.clone(),
        ]));
        let archive = files(&cf_xml);
        for (name, bytes) in &target {
            if name.starts_with("Constants/") {
                let actual = archive
                    .get(name)
                    .unwrap_or_else(|| panic!("{profile}: CF export omitted {name}"));
                assert!(
                    ibcmd_xml::equal_ignoring_structural_line_endings(bytes, actual),
                    "{profile}: {name} differs between File and CF: File {} CF {}",
                    String::from_utf8_lossy(bytes),
                    String::from_utf8_lossy(actual)
                );
            }
        }
        let xml = std::str::from_utf8(&target[ENUM]).unwrap();
        let start = xml.find(&format!("<EnumValue uuid=\"{removed}\"")).unwrap();
        let line = xml[..start].rfind('\n').map_or(start, |at| at + 1);
        let end = start + xml[start..].find("</EnumValue>").unwrap() + "</EnumValue>".len();
        let next = xml[end..].find('\n').map_or(end, |at| end + at + 1);
        let mut changed = xml.to_owned();
        changed.replace_range(line..next, "");
        target.insert(ENUM.into(), changed.into_bytes());
        let edited = dir.join("edited");
        for (name, bytes) in &target {
            write(&edited, name, bytes);
        }
        ok(&import(&edited));
        let stage = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        let mut reader = FileDb::open(&db).unwrap();
        for (table, rows) in &expected {
            assert_eq!(&reader.rows(table).unwrap(), rows, "{profile}: {table}");
            reader.verify_table_indexes(table).unwrap();
        }
        let enum_table = table_name(ENUM_KIND, enum_id);
        assert_eq!(
            reader.rows(&enum_table).unwrap(),
            vec![vec![
                Cell::Binary(reference_storage_bytes(retained.as_bytes()).to_vec()),
                Cell::Number("0".into())
            ]]
        );
        drop(reader);
        let output = dir.join("result");
        ok(&export(&output));
        let mut actual = files(&output);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, target);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), stage);
        let restore = dir.join("restored");
        fs::create_dir(&restore).unwrap();
        fs::copy(ibcmd_filedb::backup_file(&db), restore.join("1Cv8.1CD")).unwrap();
        let mut reader = FileDb::open(&restore).unwrap();
        for (table, rows) in &seeded {
            assert_eq!(&reader.rows(table).unwrap(), rows);
        }
        drop(reader);
        let repeat = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), repeat);
        let path = dir.0.clone();
        drop(dir);
        assert!(!path.exists());
    }
}

#[test]
fn own_file_eds_trailing_field_append_and_inverse_preserve_complete_state() {
    use ibcmd_filedb::{ConfigRow, FileDb, Row, TableDefinition};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        service_cache::{DB_NAMES, DB_NAMES_VERSION, rows},
    };
    use ibcmd_xml::config_dump_info::ConfigDumpInfo;

    const OWNER: &str = "CovNestedEDS_Full";
    const TABLE: &str = "ExternalDataSources/CovNestedEDS_Full/Tables/CovTable.xml";
    const FIELD: &str = "deed0000-0000-4000-8000-000000000021";
    fn logical(mut values: Vec<ConfigRow>) -> BTreeMap<String, Vec<u8>> {
        values.sort_by_key(|row| (row.file_name.to_ascii_lowercase(), row.part_no));
        let mut packed = BTreeMap::<String, Vec<u8>>::new();
        for row in values {
            packed
                .entry(row.file_name.to_ascii_lowercase())
                .or_default()
                .extend(row.binary);
        }
        packed
    }
    type Physical = BTreeMap<String, (TableDefinition, Vec<Row>, usize)>;
    fn physical(db: &mut FileDb) -> Physical {
        let definitions: Vec<_> = db
            .tables()
            .filter(|table| {
                !matches!(
                    table.name.as_str(),
                    "CONFIG" | "CONFIGSAVE" | "PARAMS" | "FILES"
                )
            })
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect();
        definitions
            .into_iter()
            .map(|definition| {
                let name = definition.name.clone();
                let data = db.rows(&name).unwrap();
                let indexes = db.verify_table_indexes(&name).unwrap();
                (name, (definition, data, indexes))
            })
            .collect()
    }
    fn identity_census(root: &Path) -> ConfigDumpInfo {
        let mut dump =
            ConfigDumpInfo::parse(&fs::read(root.join("ConfigDumpInfo.xml")).unwrap()).unwrap();
        for entry in &mut dump.entries {
            entry.config_version.clear();
        }
        dump
    }
    let write = |root: &Path, relative: &str, content: &[u8]| {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    };
    for (profile, empty) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("eds-trailing-field-inverse");
        let db = dir.join("base");
        let platform = std::ffi::OsString::from(format!("--platform={profile}"));
        let mut data = std::ffi::OsString::from("--data=");
        data.push(dir.join("data"));
        let run = |mut args: Vec<std::ffi::OsString>| {
            args.extend([db_path(&db), platform.clone(), data.clone()]);
            run_without_platform(&args)
        };
        let source = dir.join("initial");
        let empty = fixtures().join(empty);
        let public = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/1c-fixtures/coverage/{profile}/combined/native"
        ));
        let root = fs::read_to_string(empty.join("Configuration.xml")).unwrap();
        assert_eq!(root.matches("</ChildObjects>").count(), 1);
        write(
            &source,
            "Configuration.xml",
            root.replace(
                "</ChildObjects>",
                &format!("<ExternalDataSource>{OWNER}</ExternalDataSource></ChildObjects>"),
            )
            .as_bytes(),
        );
        for (name, bytes) in files(&empty.join("Languages")) {
            write(&source, &format!("Languages/{name}"), &bytes);
        }
        for name in [
            format!("ExternalDataSources/{OWNER}.xml"),
            TABLE.into(),
            format!("ExternalDataSources/{OWNER}/Cubes/CovCube.xml"),
            format!(
                "ExternalDataSources/{OWNER}/Cubes/CovCube/DimensionTables/CovDimensionTable.xml"
            ),
        ] {
            write(&source, &name, &fs::read(public.join(&name)).unwrap());
        }
        let import = |path: &Path| {
            run(vec![
                "infobase".into(),
                "config".into(),
                "import".into(),
                path.as_os_str().to_owned(),
            ])
        };
        let apply = || {
            run(vec![
                "infobase".into(),
                "config".into(),
                "apply".into(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let export = |path: &Path| {
            run(vec![
                "infobase".into(),
                "config".into(),
                "export".into(),
                path.as_os_str().to_owned(),
            ])
        };
        ok(&run(vec![
            "infobase".into(),
            "create".into(),
            "--create-database".into(),
            "--locale=en_US".into(),
        ]));
        ok(&import(&source));
        ok(&apply());
        let baseline = dir.join("baseline");
        ok(&export(&baseline));
        let original_identities = identity_census(&baseline);
        let mut expected = files(&baseline);
        expected.remove("ConfigDumpInfo.xml");
        let mut reader = FileDb::open(&db).unwrap();
        let before_params = logical(reader.config_rows("PARAMS").unwrap());
        let before_files = logical(reader.config_rows("FILES").unwrap());
        let before_data = physical(&mut reader);
        drop(reader);
        let xml = std::str::from_utf8(&expected[TABLE]).unwrap();
        let start = xml.find("\t\t\t<Field uuid=\"").unwrap();
        let end = start + xml[start..].find("</Field>").unwrap() + "</Field>".len();
        let original = &xml[start..end];
        let prefix = original.find("uuid=\"").unwrap() + 6;
        let suffix = prefix + original[prefix..].find('"').unwrap();
        let donor = original
            .replace(&original[prefix..suffix], FIELD)
            .replace("<Name>CovField</Name>", "<Name>ProbeExtraField</Name>")
            .replace(
                "<NameInDataSource>FixtureData</NameInDataSource>",
                "<NameInDataSource>ProbeExtraSource</NameInDataSource>",
            );
        assert!(
            donor.contains("<Name>ProbeExtraField</Name>")
                && donor.contains("<NameInDataSource>ProbeExtraSource</NameInDataSource>")
        );
        let eol = if xml.contains("\r\n") { "\r\n" } else { "\n" };
        let mut updated = xml.to_owned();
        updated.insert_str(end, &format!("{eol}{donor}"));
        let edited = dir.join("edited");
        let mut expected_expanded = expected.clone();
        expected_expanded.insert(TABLE.into(), updated.into_bytes());
        for (name, bytes) in &expected_expanded {
            write(&edited, name, bytes);
        }
        ok(&import(&edited));
        ok(&apply());
        let append = dir.join("append-export");
        ok(&export(&append));
        let mut expanded_ids = identity_census(&append);
        let mut added = Vec::new();
        for entry in &mut expanded_ids.entries {
            entry.children.retain(|part| {
                if part.id == FIELD {
                    added.push(part.name.clone());
                    false
                } else {
                    true
                }
            });
        }
        assert_eq!(
            added,
            [format!(
                "ExternalDataSource.{OWNER}.Table.CovTable.Field.ProbeExtraField"
            )]
        );
        assert_eq!(expanded_ids, original_identities);
        let mut actual = files(&append);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, expected_expanded, "{profile}: exact append source");
        let mut reader = FileDb::open(&db).unwrap();
        assert_eq!(physical(&mut reader), before_data);
        let added_params = logical(reader.config_rows("PARAMS").unwrap());
        for name in [rows::REGISTRY, rows::XDTO] {
            assert_ne!(
                inflate_complete_row(&before_params[name]).unwrap(),
                inflate_complete_row(&added_params[name]).unwrap()
            );
        }
        drop(reader);
        ok(&import(&baseline));
        ok(&apply());
        let inverse = dir.join("inverse-export");
        ok(&export(&inverse));
        assert_eq!(identity_census(&inverse), original_identities);
        let mut actual = files(&inverse);
        actual.remove("ConfigDumpInfo.xml");
        assert_eq!(actual, expected, "{profile}: exact inverse source");
        let mut reader = FileDb::open(&db).unwrap();
        assert!(reader.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert_eq!(physical(&mut reader), before_data);
        let inverse_params = logical(reader.config_rows("PARAMS").unwrap());
        for name in [rows::REGISTRY, rows::XDTO] {
            assert_eq!(
                inflate_complete_row(&before_params[name]).unwrap(),
                inflate_complete_row(&inverse_params[name]).unwrap(),
                "{profile}: inverse cache {name}"
            );
        }
        for name in [DB_NAMES, DB_NAMES_VERSION] {
            let name = name.to_ascii_lowercase();
            assert_eq!(
                before_params[&name], inverse_params[&name],
                "{profile}: inverse DBNames {name}"
            );
        }
        let inverse_files = logical(reader.config_rows("FILES").unwrap());
        for (name, payload) in before_files
            .iter()
            .filter(|(name, _)| name.starts_with("edb_"))
        {
            assert_eq!(
                inflate_complete_row(payload).unwrap(),
                inflate_complete_row(&inverse_files[name]).unwrap()
            );
        }
        drop(reader);
        let repeated = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), repeated);
        let own_scratch = dir.0.clone();
        drop(dir);
        assert!(
            !own_scratch.exists(),
            "{profile}: disposable EDS cycle was not cleaned before the next profile"
        );
    }
}

#[test]
fn own_file_role_rights_change_preserves_native_dependency_and_unrelated_state() {
    use ibcmd_filedb::{ConfigRow, FileDb, Row};
    use ibcmd_metadata_blob::role_rights_writer::{RightsObject, RightsRight, parse_rights_xml};
    use ibcmd_restructure::configuration_service::inflate_complete_row;

    const RIGHTS: &str = "Roles/CovObjectRights/Ext/Rights.xml";
    const TARGET: &str = "Catalog.CovRightsCatalog.StandardAttribute.Ref";
    fn unrelated_rows(db: &mut FileDb) -> BTreeMap<String, Vec<Row>> {
        let names = db
            .tables()
            .map(|table| table.name.clone())
            .filter(|name| !matches!(name.as_str(), "CONFIG" | "CONFIGSAVE" | "PARAMS" | "FILES"))
            .collect::<Vec<_>>();
        names
            .into_iter()
            .map(|name| {
                let rows = db
                    .rows(&name)
                    .unwrap_or_else(|error| panic!("read unchanged table {name}: {error}"));
                (name, rows)
            })
            .collect()
    }
    fn keyed(rows: Vec<ConfigRow>) -> BTreeMap<(String, u32), ConfigRow> {
        let count = rows.len();
        let map = rows
            .into_iter()
            .map(|row| ((row.file_name.to_ascii_lowercase(), row.part_no), row))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(map.len(), count, "duplicate stored configuration part");
        map
    }
    fn packed_body(rows: &BTreeMap<(String, u32), ConfigRow>, name: &str) -> Vec<u8> {
        let parts = rows
            .iter()
            .filter(|((owner, _), _)| owner == name)
            .collect::<Vec<_>>();
        assert!(!parts.is_empty(), "missing body {name}");
        let bytes = parts
            .iter()
            .enumerate()
            .flat_map(|(index, ((_, part), row))| {
                assert_eq!(*part as usize, index);
                row.binary.iter().copied()
            })
            .collect::<Vec<_>>();
        assert!(
            parts
                .iter()
                .all(|(_, row)| row.data_size == bytes.len() as u64)
        );
        bytes
    }

    for (platform_version, fixture_version) in
        [("8.3.27.2214", "8.3.27.2214"), ("8.5.1.1529", "8.5.1.1150")]
    {
        // The pinned public compact 2.21 Role fixture is stored under 1150;
        // the runtime tested here is the separately measured 1529 profile.
        let dir = scratch("own-role-rights-change");
        let db = dir.join("base");
        let dbarg = db_path(&db);
        let platform = std::ffi::OsString::from(format!("--platform={platform_version}"));
        let mut dataarg = std::ffi::OsString::from("--data=");
        dataarg.push(dir.join("data"));
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            dbarg.clone(),
            platform.clone(),
            dataarg.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/1c-fixtures/coverage/{fixture_version}/corpus-role-object-rights/native"
        ));
        let source = dir.join("source");
        for (relative, bytes) in files(&fixture) {
            if relative == "ConfigDumpInfo.xml" {
                continue;
            }
            let path = source.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let role = ibcmd_metadata_blob::xml::MetadataXml::parse(
            &fs::read(source.join("Roles/CovObjectRights.xml")).unwrap(),
        )
        .unwrap();
        let body_key = format!(
            "{}.0",
            role.object()
                .unwrap()
                .attr("uuid")
                .unwrap()
                .to_ascii_lowercase()
        );
        let import = |tree: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                dbarg.clone(),
                platform.clone(),
                dataarg.clone(),
                tree.to_owned().into_os_string(),
            ])
        };
        let apply = vec![
            "infobase".into(),
            "config".into(),
            "apply".into(),
            dbarg.clone(),
            platform.clone(),
            dataarg.clone(),
            "--force".into(),
            "--dynamic=disable".into(),
        ];
        let export = |out: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                dbarg.clone(),
                platform.clone(),
                dataarg.clone(),
                out.to_owned().into_os_string(),
            ])
        };
        ok(&import(&source));
        ok(&run_without_platform(&apply));
        let baseline = dir.join("baseline");
        ok(&export(&baseline));
        let old_image = fs::read(db.join("1Cv8.1CD")).unwrap();
        let catalog = ibcmd_filedb::catalog_from_image(old_image).unwrap();
        let mut active = FileDb::open(&db).unwrap();
        assert!(active.config_rows("CONFIGSAVE").unwrap().is_empty());
        let before = keyed(active.config_rows("CONFIG").unwrap());
        let params = active.config_rows("PARAMS").unwrap();
        let before_files = keyed(active.config_rows("FILES").unwrap());
        let unchanged_rows = unrelated_rows(&mut active);
        drop(active);

        let edited = dir.join("edited");
        for (relative, bytes) in files(&baseline) {
            if relative == "ConfigDumpInfo.xml" {
                continue;
            }
            let path = edited.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let old_xml = fs::read_to_string(edited.join(RIGHTS)).unwrap();
        assert_eq!(old_xml.matches("</Rights>").count(), 1);
        // Deliberately noncanonical but valid source. The measured native
        // main-field rule must materialize Edit=false after this View=false.
        let changed = old_xml.replace("</Rights>", &format!("\n  <object><name>{TARGET}</name><right><name>View</name><value>false</value></right></object>\n</Rights>"));
        fs::write(edited.join(RIGHTS), changed.as_bytes()).unwrap();
        ok(&import(&edited));

        let mut staged = FileDb::open(&db).unwrap();
        assert_eq!(keyed(staged.config_rows("CONFIG").unwrap()), before);
        assert_eq!(staged.config_rows("PARAMS").unwrap(), params);
        assert_eq!(keyed(staged.config_rows("FILES").unwrap()), before_files);
        assert_eq!(unrelated_rows(&mut staged), unchanged_rows);
        let staged_rows = keyed(staged.config_rows("CONFIGSAVE").unwrap());
        assert_eq!(
            String::from_utf8(inflate_complete_row(&packed_body(&staged_rows, "deleted")).unwrap())
                .unwrap()
                .trim_start_matches('\u{feff}')
                .trim(),
            "0"
        );
        let staged_body = packed_body(&staged_rows, &body_key);
        let staged_plain = inflate_complete_row(&staged_body).unwrap();
        let pair = format!(
            "{{0,{},-1,{},-1}}",
            ibcmd_1c_vocab::role_right_uuid("View").unwrap(),
            ibcmd_1c_vocab::role_right_uuid("Edit").unwrap()
        );
        assert!(String::from_utf8_lossy(&staged_plain).contains(&pair));
        assert_ne!(
            inflate_complete_row(&packed_body(&before, &body_key)).unwrap(),
            staged_plain
        );
        let replaced = staged_rows
            .keys()
            .filter(|(name, _)| name != "deleted")
            .map(|(name, _)| name.clone())
            .collect::<BTreeSet<_>>();
        let mut expected = before.clone();
        expected.retain(|(name, _), _| !replaced.contains(name));
        expected.extend(
            staged_rows
                .into_iter()
                .filter(|((name, _), _)| name != "deleted"),
        );
        drop(staged);

        let previous_clock = params
            .iter()
            .find(|row| {
                row.file_name
                    .eq_ignore_ascii_case(ibcmd_restructure::service_cache::SI_VERSIONS)
            })
            .unwrap()
            .modified;
        if ibcmd_filedb::Timestamp::now_local().unwrap() <= previous_clock {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        let staged_image = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&run_without_platform(&apply));
        assert_eq!(
            fs::read(ibcmd_filedb::backup_file(&db)).unwrap(),
            staged_image
        );
        let mut post = FileDb::open(&db).unwrap();
        assert!(post.config_rows("CONFIGSAVE").unwrap().is_empty());
        let after = keyed(post.config_rows("CONFIG").unwrap());
        assert_eq!(after, expected, "{platform_version}: exact stage promotion");
        assert_eq!(packed_body(&after, &body_key), staged_body);
        assert_eq!(
            after.keys().collect::<Vec<_>>(),
            before.keys().collect::<Vec<_>>()
        );
        for (key, row) in &before {
            if key.0 != body_key && key.0 != "versions" {
                assert_eq!(after[key].binary, row.binary, "{} unrelated payload", key.0);
            }
        }
        assert_module_only_service_epoch(&params, &post.config_rows("PARAMS").unwrap());
        assert_eq!(unrelated_rows(&mut post), unchanged_rows);
        let after_files = keyed(post.config_rows("FILES").unwrap());
        assert_eq!(
            after_files.keys().collect::<Vec<_>>(),
            before_files.keys().collect::<Vec<_>>()
        );
        for (key, row) in &before_files {
            if key.0 != "mobileversions.dat" {
                assert_eq!(after_files[key], *row, "{} unrelated Files", key.0);
            }
        }
        let old_mobile = packed_body(&before_files, "mobileversions.dat");
        let new_mobile = packed_body(&after_files, "mobileversions.dat");
        let mobile_text = String::from_utf8(new_mobile.clone()).unwrap();
        let fresh = uuid::Uuid::parse_str(
            mobile_text
                .trim_start_matches('\u{feff}')
                .trim_matches(['{', '}'])
                .split(',')
                .nth(1)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(fresh.get_version(), Some(uuid::Version::Random));
        assert!(!String::from_utf8_lossy(&old_mobile).contains(&fresh.to_string()));
        assert_eq!(
            ibcmd_config_apply::mssql_config_apply::versions::mobile_versions_prepend(
                &old_mobile,
                fresh
            )
            .unwrap(),
            new_mobile
        );
        drop(post);
        assert_eq!(
            ibcmd_filedb::catalog_from_image(fs::read(db.join("1Cv8.1CD")).unwrap()).unwrap(),
            catalog
        );

        let exported = dir.join("post-export");
        ok(&export(&exported));
        assert_same_tree(&baseline, &exported, &["ConfigDumpInfo.xml", RIGHTS]);
        let mut expected_xml = parse_rights_xml(old_xml.as_bytes()).unwrap();
        expected_xml.objects.push(RightsObject {
            name: TARGET.to_owned(),
            rights: vec![
                RightsRight {
                    name: "View".to_owned(),
                    value: false,
                    restrictions: vec![],
                },
                RightsRight {
                    name: "Edit".to_owned(),
                    value: false,
                    restrictions: vec![],
                },
            ],
        });
        let exported_bytes = fs::read(exported.join(RIGHTS)).unwrap();
        let mut actual_xml = parse_rights_xml(&exported_bytes).unwrap();
        expected_xml.objects.sort_by(|a, b| a.name.cmp(&b.name));
        actual_xml.objects.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(actual_xml, expected_xml);
        let canonical = old_xml.replace("</Rights>", &format!("\t<object>\r\n\t\t<name>{TARGET}</name>\r\n\t\t<right>\r\n\t\t\t<name>View</name>\r\n\t\t\t<value>false</value>\r\n\t\t</right>\r\n\t\t<right>\r\n\t\t\t<name>Edit</name>\r\n\t\t\t<value>false</value>\r\n\t\t</right>\r\n\t</object>\r\n</Rights>"));
        assert_eq!(exported_bytes, canonical.as_bytes());

        let applied_image = fs::read(db.join("1Cv8.1CD")).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        ok(&run_without_platform(&apply));
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), applied_image);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
        let malformed = canonical.replace(TARGET, "Catalog.CovRightsCatalog.Attribute.Unbound");
        assert_ne!(malformed, canonical);
        fs::write(edited.join(RIGHTS), malformed).unwrap();
        let refusal = import(&edited);
        assert!(
            !refusal.status.success(),
            "unbound Rights reference admitted on {platform_version}"
        );
        let diagnostic = String::from_utf8_lossy(&refusal.stderr);
        assert!(
            diagnostic.contains("Unbound")
                || diagnostic.contains("Rights.xml")
                || diagnostic.contains("Role rights"),
            "unexpected refusal: {diagnostic}"
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), applied_image);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
        assert!(
            FileDb::open(&db)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn existing_role_rename_retains_the_owner_and_unchanged_rights_in_source_stage() {
    use ibcmd_filedb::{ConfigRow, FileDb};
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    use ibcmd_v8::reader::StreamingReader;

    fn archive_rows(path: &Path) -> BTreeMap<String, (Vec<u8>, Option<Vec<u8>>)> {
        let mut reader = StreamingReader::open_default(fs::File::open(path).unwrap()).unwrap();
        (0..reader.index().entries.len())
            .map(|i| {
                (
                    reader.index().entries[i].name.clone(),
                    (
                        reader.read_entry_header(i).unwrap(),
                        reader.read_entry_data_checked(i, &mut || Ok(())).unwrap(),
                    ),
                )
            })
            .collect()
    }

    fn packed_rows(rows: &[ConfigRow]) -> BTreeMap<String, Vec<u8>> {
        let mut physical = rows.iter().collect::<Vec<_>>();
        physical.sort_by_key(|row| (row.file_name.to_ascii_lowercase(), row.part_no));
        let mut packed = BTreeMap::<String, Vec<u8>>::new();
        for row in physical {
            packed
                .entry(row.file_name.to_ascii_lowercase())
                .or_default()
                .extend(&row.binary);
        }
        packed
    }

    fn rename_role(tree: &Path) {
        let descriptor = tree.join("Roles/CovObjectRights.xml");
        let body = tree.join("Roles/CovObjectRights");
        let xml = fs::read_to_string(&descriptor).unwrap();
        assert_eq!(xml.matches("<Name>CovObjectRights</Name>").count(), 1);
        fs::write(
            &descriptor,
            xml.replace(
                "<Name>CovObjectRights</Name>",
                "<Name>CovRoleRenamed</Name>",
            ),
        )
        .unwrap();
        fs::rename(&descriptor, tree.join("Roles/CovRoleRenamed.xml")).unwrap();
        fs::rename(&body, tree.join("Roles/CovRoleRenamed")).unwrap();
        let root = tree.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        assert_eq!(xml.matches("<Role>CovObjectRights</Role>").count(), 1);
        fs::write(
            root,
            xml.replace(
                "<Role>CovObjectRights</Role>",
                "<Role>CovRoleRenamed</Role>",
            ),
        )
        .unwrap();
    }

    for (platform_version, fixture_version) in
        [("8.3.27.2214", "8.3.27.2214"), ("8.5.1.1529", "8.5.1.1150")]
    {
        let dir = scratch("own-role-identity-rename");
        let db = dir.join("base");
        let platform = std::ffi::OsString::from(format!("--platform={platform_version}"));
        let mut data = std::ffi::OsString::from("--data=");
        data.push(dir.join("data"));
        let connection = [db_path(&db), platform.clone(), data];
        let run_config = |command: &str, extra: &[std::ffi::OsString]| {
            let mut args = vec!["infobase".into(), "config".into(), command.into()];
            args.extend(connection.iter().cloned());
            args.extend(extra.iter().cloned());
            run_without_platform(&args)
        };
        let mut create = vec!["infobase".into(), "create".into()];
        create.extend(connection.iter().cloned());
        create.extend(["--locale=en_US".into(), "--create-database".into()]);
        ok(&run_without_platform(&create));
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/1c-fixtures/coverage/{fixture_version}/corpus-role-object-rights/native"
        ));
        let source = dir.join("source");
        for (relative, bytes) in files(&fixture) {
            if relative != "ConfigDumpInfo.xml" {
                let path = source.join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
        }
        let role = ibcmd_metadata_blob::xml::MetadataXml::parse(
            &fs::read(source.join("Roles/CovObjectRights.xml")).unwrap(),
        )
        .unwrap();
        let key = role
            .object()
            .unwrap()
            .attr("uuid")
            .unwrap()
            .to_ascii_lowercase();
        let rights = format!("{key}.0");
        ok(&run_config("import", &[source.into_os_string()]));
        ok(&run_config(
            "apply",
            &["--force".into(), "--dynamic=disable".into()],
        ));
        let mut active = FileDb::open(&db).unwrap();
        let active_rows = active.config_rows("CONFIG").unwrap();
        let before_params = active.config_rows("PARAMS").unwrap();
        let before_files = active.config_rows("FILES").unwrap();
        let other_names = active
            .tables()
            .map(|table| table.name.clone())
            .filter(|name| !matches!(name.as_str(), "CONFIG" | "CONFIGSAVE" | "PARAMS" | "FILES"))
            .collect::<Vec<_>>();
        let before_data = other_names
            .iter()
            .map(|name| (name.clone(), active.rows(name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        let before = packed_rows(&active_rows);
        assert!(before.contains_key(&rights));
        assert!(active.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(active);
        let profile = if platform_version == "8.3.27.2214" {
            ibcmd_config_apply::restructure::bootstrap::BootstrapProfile::Platform83
        } else {
            ibcmd_config_apply::restructure::bootstrap::BootstrapProfile::Platform85
        };
        let project_prepared = || {
            let image = fs::read(db.join("1Cv8.1CD")).unwrap();
            let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
            let snapshot = ibcmd_config_apply::snapshot::file::read(&mut session)
                .unwrap()
                .configuration;
            let proof =
                ibcmd_config_apply::portable::project_root_registry_stage(&snapshot, profile)
                    .unwrap();
            assert_eq!(proof.source_fingerprint(), snapshot.fingerprint().unwrap());
            drop(session);
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), image);
            proof
        };
        let base = dir.join("active.cf");
        ok(&run_config(
            "save",
            &["--db".into(), base.clone().into_os_string()],
        ));
        let base_bytes = fs::read(&base).unwrap();
        let cf_before = archive_rows(&base);
        let before_versions = ibcmd_rs::mssql_dump::stored_config_versions(
            &cf_before
                .iter()
                .map(|(name, (_, bytes))| (name.clone(), bytes.clone().unwrap()))
                .collect::<Vec<_>>(),
        )
        .unwrap();

        // Exercise the full base export and its separately base-bound index.
        for (indexed, change_rights) in [(false, false), (true, false), (true, true)] {
            let suffix = if change_rights {
                "true-edit".to_owned()
            } else {
                indexed.to_string()
            };
            let tree = dir.join(format!("tree-{suffix}"));
            let mut export = vec![
                "cf".into(),
                "export".into(),
                base.clone().into_os_string(),
                tree.clone().into_os_string(),
                platform.clone(),
            ];
            if indexed {
                export.push("--index".into());
            }
            ok(&run_without_platform(&export));
            let old_rights = fs::read(tree.join("Roles/CovObjectRights/Ext/Rights.xml")).unwrap();
            rename_role(&tree);
            assert_eq!(
                fs::read(tree.join("Roles/CovRoleRenamed/Ext/Rights.xml")).unwrap(),
                old_rights
            );
            if change_rights {
                let old = String::from_utf8(old_rights).unwrap();
                let new = old.replacen(
                    "<setForNewObjects>false</setForNewObjects>",
                    "<setForNewObjects>true</setForNewObjects>",
                    1,
                );
                assert_ne!(old, new);
                fs::write(tree.join("Roles/CovRoleRenamed/Ext/Rights.xml"), new).unwrap();
            }
            let output = dir.join(format!("renamed-{suffix}.cf"));
            ok(&run_without_platform(&[
                "cf".into(),
                "load".into(),
                tree.clone().into_os_string(),
                output.clone().into_os_string(),
                "--base".into(),
                base.clone().into_os_string(),
                platform.clone(),
            ]));
            let renamed = archive_rows(&output);
            assert_eq!(
                renamed.keys().collect::<Vec<_>>(),
                cf_before.keys().collect::<Vec<_>>()
            );
            if change_rights {
                assert_ne!(renamed[&rights], cf_before[&rights]);
                let packed = renamed[&rights].1.as_ref().unwrap();
                let raw = String::from_utf8(inflate_complete_row(packed).unwrap()).unwrap();
                let pair = format!(
                    "{{0,{},1,{},1}}",
                    ibcmd_1c_vocab::role_right_uuid("Read").unwrap(),
                    ibcmd_1c_vocab::role_right_uuid("View").unwrap()
                );
                assert!(
                    raw.contains(&pair),
                    "explicit granted values must remain in the stored body: {raw}"
                );
                assert!(ibcmd_compiler_families::compiler::bodies::rights::decode_compatible_role_rights(packed, false).unwrap().summary().set_for_new_objects);
            } else {
                assert_eq!(renamed[&rights], cf_before[&rights]);
            }
            assert_ne!(renamed[&key], cf_before[&key]);
            let versions = ibcmd_rs::mssql_dump::stored_config_versions(
                &renamed
                    .iter()
                    .map(|(name, (_, bytes))| (name.clone(), bytes.clone().unwrap()))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
            if change_rights {
                assert_ne!(versions[&rights], before_versions[&rights]);
            } else {
                assert_eq!(versions[&rights], before_versions[&rights]);
            }
            assert_ne!(versions[&key], before_versions[&key]);
            if indexed {
                let sidecar = fs::read_to_string(tree.join(".ibcmd/index.tsv")).unwrap();
                assert!(
                    sidecar
                        .lines()
                        .any(|line| line.ends_with("\tRoles/CovRoleRenamed.xml"))
                );
                assert!(
                    sidecar
                        .lines()
                        .any(|line| line.ends_with("\tRoles/CovRoleRenamed/Ext/Rights.xml"))
                );
                assert!(!sidecar.contains("\tRoles/CovObjectRights"));
            }
            let actual = dir.join(format!("readback-{suffix}"));
            ok(&run_without_platform(&[
                "cf".into(),
                "export".into(),
                output.into_os_string(),
                actual.clone().into_os_string(),
                platform.clone(),
            ]));
            if change_rights {
                let rights_path = "Roles/CovRoleRenamed/Ext/Rights.xml";
                assert_same_tree(
                    &tree,
                    &actual,
                    &["ConfigDumpInfo.xml", ".ibcmd/index.tsv", rights_path],
                );
                let source_rights = ibcmd_metadata_blob::role_rights_writer::parse_rights_xml(
                    &fs::read(tree.join(rights_path)).unwrap(),
                )
                .unwrap();
                let exported_rights = ibcmd_metadata_blob::role_rights_writer::parse_rights_xml(
                    &fs::read(actual.join(rights_path)).unwrap(),
                )
                .unwrap();
                assert!(source_rights.set_for_new_objects && exported_rights.set_for_new_objects);
                assert_eq!(source_rights.objects[0].rights.len(), 2);
                assert!(exported_rights.objects.is_empty());
                assert_eq!(
                    source_rights.set_for_attributes_by_default,
                    exported_rights.set_for_attributes_by_default
                );
                assert_eq!(
                    source_rights.independent_rights_of_child_objects,
                    exported_rights.independent_rights_of_child_objects
                );
                assert_eq!(source_rights.templates, exported_rights.templates);
            } else {
                assert_same_tree(&tree, &actual, &["ConfigDumpInfo.xml", ".ibcmd/index.tsv"]);
            }
            assert_eq!(fs::read(&base).unwrap(), base_bytes);
        }

        let tree = dir.join("tree-false");
        ok(&run_config("import", &[tree.clone().into_os_string()]));
        let mut staged = FileDb::open(&db).unwrap();
        assert_eq!(staged.config_rows("CONFIG").unwrap(), active_rows);
        assert_eq!(staged.config_rows("PARAMS").unwrap(), before_params);
        assert_eq!(staged.config_rows("FILES").unwrap(), before_files);
        for (name, rows) in &before_data {
            assert_eq!(&staged.rows(name).unwrap(), rows);
        }
        let pending = packed_rows(&staged.config_rows("CONFIGSAVE").unwrap());
        assert!(
            ibcmd_module_blob::parse_deleted_plain(
                &inflate_complete_row(&pending["deleted"]).unwrap()
            )
            .unwrap()
            .is_empty()
        );
        assert_ne!(pending[&key], before[&key]);
        assert_eq!(
            pending.get(&rights).unwrap_or(&before[&rights]),
            &before[&rights]
        );
        let mut effective = before.clone();
        effective.extend(pending.into_iter().filter(|(name, _)| name != "deleted"));
        let versions = ibcmd_rs::mssql_dump::stored_config_versions(
            &effective.into_iter().collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(versions[&rights], before_versions[&rights]);
        drop(staged);
        let proof = project_prepared();
        assert!(proof.added_rows.is_empty() && proof.removed_rows.is_empty());
        assert_eq!(proof.registry.modified.len(), 1);
        let rename = &proof.registry.modified[0];
        assert_eq!(rename.before.uuid, key);
        assert_eq!(rename.before_name, "CovObjectRights");
        assert_eq!(rename.after_name, "CovRoleRenamed");
        assert!(
            rename.descriptor_changed && rename.registry_header_changed && !rename.body_changed
        );

        // Import the simultaneous rename/flag edit through the actual File
        // route too: the stage guard must bind the suppressed explicit grants
        // to their declared target without touching the active configuration.
        let changed = dir.join("tree-true-edit");
        ok(&run_config("import", &[changed.into_os_string()]));
        let mut staged = FileDb::open(&db).unwrap();
        assert_eq!(staged.config_rows("CONFIG").unwrap(), active_rows);
        assert_eq!(staged.config_rows("PARAMS").unwrap(), before_params);
        assert_eq!(staged.config_rows("FILES").unwrap(), before_files);
        for (name, rows) in &before_data {
            assert_eq!(&staged.rows(name).unwrap(), rows);
        }
        let pending = packed_rows(&staged.config_rows("CONFIGSAVE").unwrap());
        let packed = &pending[&rights];
        let raw = String::from_utf8(inflate_complete_row(packed).unwrap()).unwrap();
        let pair = format!(
            "{{0,{},1,{},1}}",
            ibcmd_1c_vocab::role_right_uuid("Read").unwrap(),
            ibcmd_1c_vocab::role_right_uuid("View").unwrap()
        );
        assert!(raw.contains(&pair));
        assert!(
            ibcmd_compiler_families::compiler::bodies::rights::decode_compatible_role_rights(
                packed, false
            )
            .unwrap()
            .summary()
            .set_for_new_objects
        );
        drop(staged);
        let proof = project_prepared();
        assert!(proof.added_rows.is_empty() && proof.removed_rows.is_empty());
        let rename_and_rights = &proof.registry.modified[0];
        assert_eq!(rename_and_rights.before.uuid, key);
        assert!(
            rename_and_rights.descriptor_changed
                && rename_and_rights.registry_header_changed
                && rename_and_rights.body_changed
        );

        // Removing only the optional Rights body keeps the top-level Role and
        // its exact registry record. This is a real source import, not an
        // invented ConfigSave image.
        let no_body = dir.join("tree-retained-no-rights");
        ok(&run_without_platform(&[
            "cf".into(),
            "export".into(),
            base.clone().into_os_string(),
            no_body.clone().into_os_string(),
            platform.clone(),
        ]));
        fs::remove_file(no_body.join("Roles/CovObjectRights/Ext/Rights.xml")).unwrap();
        ok(&run_config("import", &[no_body.into_os_string()]));
        let proof = project_prepared();
        assert_eq!(proof.removed_rows, [rights.clone()].into_iter().collect());
        assert!(
            proof.added_rows.is_empty()
                && proof.registry.added.is_empty()
                && proof.registry.removed.is_empty()
        );
        let removal = &proof.registry.modified[0];
        assert_eq!(removal.before.uuid, key);
        assert!(
            removal.body_changed && !removal.descriptor_changed && !removal.registry_header_changed
        );
        assert_eq!(
            removal.before.service,
            ibcmd_config_apply::restructure::bootstrap::RootLeafService::RoleSecurity {
                has_body: true
            }
        );
        assert_eq!(
            removal.after.service,
            ibcmd_config_apply::restructure::bootstrap::RootLeafService::RoleSecurity {
                has_body: false
            }
        );
        assert_eq!(
            proof.registry.registry.bytes,
            packed_rows(&before_params)[ibcmd_restructure::service_cache::rows::REGISTRY]
        );

        // Another descriptor claiming the retained UUID is ambiguous, not a
        // second object. A refused import must leave the valid stage exact.
        let descriptor = fs::read_to_string(tree.join("Roles/CovRoleRenamed.xml")).unwrap();
        fs::write(
            tree.join("Roles/CovRoleDuplicate.xml"),
            descriptor.replace(
                "<Name>CovRoleRenamed</Name>",
                "<Name>CovRoleDuplicate</Name>",
            ),
        )
        .unwrap();
        let root = tree.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        fs::write(
            root,
            xml.replace(
                "<Role>CovRoleRenamed</Role>",
                "<Role>CovRoleRenamed</Role>\r\n\t\t\t<Role>CovRoleDuplicate</Role>",
            ),
        )
        .unwrap();
        let image = fs::read(db.join("1Cv8.1CD")).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        assert!(
            !run_config("import", &[tree.into_os_string()])
                .status
                .success()
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), image);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
    }
}

#[test]
fn default_role_source_stage_clears_the_pair_and_removes_the_bound_role() {
    use ibcmd_filedb::{ConfigRow, FileDb};
    use ibcmd_restructure::{brace, configuration_service::inflate_complete_row};
    use ibcmd_schema::configuration_root::{
        ConfigurationDefaultRolesLayout as Roles, ConfigurationTextPropertiesLayout as Layout,
    };

    fn packed(rows: &[ConfigRow], key: &str) -> Vec<u8> {
        let mut parts = rows
            .iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(key))
            .collect::<Vec<_>>();
        parts.sort_by_key(|row| row.part_no);
        assert!(!parts.is_empty(), "missing native row {key}");
        parts
            .iter()
            .flat_map(|row| row.binary.iter().copied())
            .collect()
    }

    for (platform_version, fixture_version) in
        [("8.3.27.2214", "8.3.27.2214"), ("8.5.1.1529", "8.5.1.1150")]
    {
        let dir = scratch("own-default-role-source-stage");
        let db = dir.join("base");
        let platform = std::ffi::OsString::from(format!("--platform={platform_version}"));
        let mut data = std::ffi::OsString::from("--data=");
        data.push(dir.join("data"));
        let connection = [db_path(&db), platform.clone(), data];
        let run_config = |command: &str, extra: &[std::ffi::OsString]| {
            let mut args = vec!["infobase".into(), "config".into(), command.into()];
            args.extend(connection.iter().cloned());
            args.extend(extra.iter().cloned());
            run_without_platform(&args)
        };
        let mut create = vec!["infobase".into(), "create".into()];
        create.extend(connection.iter().cloned());
        create.extend(["--locale=en_US".into(), "--create-database".into()]);
        ok(&run_without_platform(&create));
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/1c-fixtures/coverage/{fixture_version}/corpus-role-object-rights/native"
        ));
        let source = dir.join("source");
        for (relative, bytes) in files(&fixture) {
            if relative == "ConfigDumpInfo.xml" {
                continue;
            }
            let path = source.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let root_file = source.join("Configuration.xml");
        let config = fs::read_to_string(&root_file).unwrap();
        let role = ibcmd_metadata_blob::xml::MetadataXml::parse(
            &fs::read(source.join("Roles/CovObjectRights.xml")).unwrap(),
        )
        .unwrap();
        let role = role
            .object()
            .unwrap()
            .attr("uuid")
            .unwrap()
            .to_ascii_lowercase();
        let rights = format!("{role}.0");
        let root_key = ibcmd_metadata_blob::xml::MetadataXml::parse(config.as_bytes())
            .unwrap()
            .object()
            .unwrap()
            .attr("uuid")
            .unwrap()
            .to_ascii_lowercase();
        let default_roles = "<DefaultRoles>\r\n\t\t\t\t<xr:Item xsi:type=\"xr:MDObjectRef\">Role.CovObjectRights</xr:Item>\r\n\t\t\t</DefaultRoles>";
        assert_eq!(config.matches("<DefaultRoles/>").count(), 1);
        fs::write(&root_file, config.replace("<DefaultRoles/>", default_roles)).unwrap();
        ok(&run_config("import", &[source.into_os_string()]));
        ok(&run_config(
            "apply",
            &["--force".into(), "--dynamic=disable".into()],
        ));
        let mut active = FileDb::open(&db).unwrap();
        let before = active.config_rows("CONFIG").unwrap();
        let params = active.config_rows("PARAMS").unwrap();
        let files_before = active.config_rows("FILES").unwrap();
        let names = active
            .tables()
            .map(|table| table.name.clone())
            .filter(|name| !matches!(name.as_str(), "CONFIG" | "CONFIGSAVE" | "PARAMS" | "FILES"))
            .collect::<Vec<_>>();
        let unrelated = names
            .iter()
            .map(|name| (name.clone(), active.rows(name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        assert!(active.config_rows("CONFIGSAVE").unwrap().is_empty());
        let root_row =
            brace::parse_row(&inflate_complete_row(&packed(&before, &root_key)).unwrap()).unwrap();
        let before_fields = root_row
            .at(&Layout::PROPERTIES_PATH)
            .unwrap()
            .as_list()
            .unwrap();
        assert_eq!(
            before_fields[Roles::FIRST_ROLE].as_atom(),
            Some(role.as_str())
        );
        assert_eq!(
            before_fields[Roles::REFERENCES]
                .at(&[2, 2, 1])
                .unwrap()
                .as_atom(),
            Some(role.as_str())
        );
        drop(active);

        let base = dir.join("active.cf");
        ok(&run_config(
            "save",
            &["--db".into(), base.clone().into_os_string()],
        ));
        let base_bytes = fs::read(&base).unwrap();
        let tree = dir.join("edit");
        ok(&run_without_platform(&[
            "cf".into(),
            "export".into(),
            base.clone().into_os_string(),
            tree.clone().into_os_string(),
            platform.clone(),
        ]));
        let root_path = tree.join("Configuration.xml");
        let original = fs::read_to_string(&root_path).unwrap();
        assert_eq!(original.matches(default_roles).count(), 1);
        let cleared = original.replace(default_roles, "<DefaultRoles/>");
        fs::write(&root_path, &cleared).unwrap();
        ok(&run_config("import", &[tree.clone().into_os_string()]));
        let mut stage = FileDb::open(&db).unwrap();
        let staged = stage.config_rows("CONFIGSAVE").unwrap();
        let cleared_root =
            brace::parse_row(&inflate_complete_row(&packed(&staged, &root_key)).unwrap()).unwrap();
        let actual = cleared_root
            .at(&Layout::PROPERTIES_PATH)
            .unwrap()
            .as_list()
            .unwrap();
        assert_eq!(actual[Roles::FIRST_ROLE].as_atom(), Some(brace::NIL_UUID));
        assert_eq!(
            actual[Roles::REFERENCES],
            brace::Brace::list(vec![brace::Brace::num(0), brace::Brace::num(0)])
        );
        for (i, (old, new)) in before_fields.iter().zip(actual).enumerate() {
            if i != Roles::FIRST_ROLE && i != Roles::REFERENCES {
                assert_eq!(old, new, "unrelated property {i}");
            }
        }
        assert_eq!(stage.config_rows("CONFIG").unwrap(), before);
        drop(stage);
        let profile = if platform_version == "8.3.27.2214" {
            ibcmd_config_apply::restructure::bootstrap::BootstrapProfile::Platform83
        } else {
            ibcmd_config_apply::restructure::bootstrap::BootstrapProfile::Platform85
        };
        let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
        let snapshot = ibcmd_config_apply::snapshot::file::read(&mut session)
            .unwrap()
            .configuration;
        let default_change =
            ibcmd_config_apply::portable::project_root_registry_stage(&snapshot, profile).unwrap();
        assert!(default_change.registry.root_nonmembership_changed);
        assert!(!default_change.registry.other_root_nonmembership_changed);
        let defaults = default_change.registry.default_roles.as_ref().unwrap();
        assert_eq!(defaults.before, vec![role.clone()]);
        assert!(defaults.after.is_empty());
        assert!(default_change.added_rows.is_empty() && default_change.removed_rows.is_empty());
        assert_eq!(
            default_change.registry.registry.bytes,
            packed(&params, ibcmd_restructure::service_cache::rows::REGISTRY)
        );
        drop(session);

        // Remove the now-unreferenced role from the source entirely, then
        // prove direct CF readback and the actual pending File deletion set.
        assert_eq!(
            cleared
                .matches("\t\t\t<Role>CovObjectRights</Role>\r\n")
                .count(),
            1
        );
        let removed = cleared.replace("\t\t\t<Role>CovObjectRights</Role>\r\n", "");
        fs::write(&root_path, &removed).unwrap();
        fs::remove_file(tree.join("Roles/CovObjectRights.xml")).unwrap();
        fs::remove_dir_all(tree.join("Roles/CovObjectRights")).unwrap();
        let cf = dir.join("removed.cf");
        ok(&run_without_platform(&[
            "cf".into(),
            "load".into(),
            tree.clone().into_os_string(),
            cf.clone().into_os_string(),
            "--base".into(),
            base.clone().into_os_string(),
            platform.clone(),
        ]));
        let result = dir.join("exported");
        ok(&run_without_platform(&[
            "cf".into(),
            "export".into(),
            cf.into_os_string(),
            result.clone().into_os_string(),
            platform.clone(),
        ]));
        assert_same_tree(&tree, &result, &["ConfigDumpInfo.xml"]);
        assert_eq!(fs::read(&base).unwrap(), base_bytes);
        ok(&run_config("import", &[tree.clone().into_os_string()]));
        let mut stage = FileDb::open(&db).unwrap();
        let staged = stage.config_rows("CONFIGSAVE").unwrap();
        let deleted = ibcmd_module_blob::parse_deleted_plain(
            &inflate_complete_row(&packed(&staged, "deleted")).unwrap(),
        )
        .unwrap();
        let deleted = deleted
            .into_iter()
            .map(|(key, _)| key.to_ascii_lowercase())
            .collect::<std::collections::BTreeSet<_>>();
        assert!(
            deleted.contains(&role) && deleted.contains(&rights),
            "missing Role deletion: {deleted:?}"
        );
        assert_eq!(stage.config_rows("CONFIG").unwrap(), before);
        assert_eq!(stage.config_rows("PARAMS").unwrap(), params);
        assert_eq!(stage.config_rows("FILES").unwrap(), files_before);
        for (name, rows) in &unrelated {
            assert_eq!(&stage.rows(name).unwrap(), rows);
        }
        drop(stage);
        // Read the real own-prepared stage through the same locked snapshot
        // as publication. Registry projection is not yet security apply.
        use ibcmd_config_apply::{
            portable::project_root_registry_stage, restructure::bootstrap::RootLeafService,
        };
        let unchanged = fs::read(db.join("1Cv8.1CD")).unwrap();
        let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
        let snapshot = ibcmd_config_apply::snapshot::file::read(&mut session)
            .unwrap()
            .configuration;
        let proof = project_root_registry_stage(&snapshot, profile).unwrap();
        assert_eq!(proof.source_fingerprint(), snapshot.fingerprint().unwrap());
        assert_eq!(
            proof.removed_rows,
            [role.clone(), rights.clone()].into_iter().collect()
        );
        assert!(proof.added_rows.is_empty() && proof.registry.added.is_empty());
        assert!(proof.registry.root_nonmembership_changed);
        assert!(!proof.registry.other_root_nonmembership_changed);
        let defaults = proof.registry.default_roles.as_ref().unwrap();
        assert_eq!(defaults.before, vec![role.clone()]);
        assert!(defaults.after.is_empty());
        assert_eq!(proof.registry.removed.len(), 1);
        assert_eq!(
            proof.registry.removed[0].service,
            RootLeafService::RoleSecurity { has_body: true }
        );
        drop(session);
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), unchanged);
        // A dangling default after removal is refused without replacing the
        // valid stage or its independent File backup.
        fs::write(
            &root_path,
            removed.replace("<DefaultRoles/>", default_roles),
        )
        .unwrap();
        let image = fs::read(db.join("1Cv8.1CD")).unwrap();
        let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
        assert!(
            !run_config("import", &[tree.into_os_string()])
                .status
                .success()
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), image);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);

        // Publication must address the exact stored Role, its optional
        // Rights and the default reference as one transition. The malformed
        // source did not replace the previously bound valid stage.
        ok(&run_config(
            "apply",
            &["--force".into(), "--dynamic=disable".into()],
        ));
        let mut applied = FileDb::open(&db).unwrap();
        assert!(applied.config_rows("CONFIGSAVE").unwrap().is_empty());
        let active_after = applied.config_rows("CONFIG").unwrap();
        assert!(
            !active_after
                .iter()
                .any(|row| row.file_name.eq_ignore_ascii_case(&role)
                    || row.file_name.eq_ignore_ascii_case(&rights))
        );
        assert_eq!(
            packed(
                &applied.config_rows("PARAMS").unwrap(),
                ibcmd_restructure::service_cache::rows::REGISTRY
            ),
            proof.registry.registry.bytes
        );
        for (name, rows) in &unrelated {
            assert_eq!(&applied.rows(name).unwrap(), rows);
        }
        drop(applied);
        let after_dir = dir.join("role-removed-export");
        ok(&run_config("export", &[after_dir.clone().into_os_string()]));
        assert!(!after_dir.join("Roles/CovObjectRights.xml").exists());
        assert!(
            fs::read_to_string(after_dir.join("Configuration.xml"))
                .unwrap()
                .contains("<DefaultRoles/>")
        );
        ok(&run_config(
            "import",
            &[dir.join("source").into_os_string()],
        ));
        ok(&run_config(
            "apply",
            &["--force".into(), "--dynamic=disable".into()],
        ));
        let mut restored = FileDb::open(&db).unwrap();
        assert!(restored.config_rows("CONFIGSAVE").unwrap().is_empty());
        let restored_rows = restored.config_rows("CONFIG").unwrap();
        assert_eq!(packed(&restored_rows, &rights), packed(&before, &rights));
        assert_eq!(
            packed(
                &restored.config_rows("PARAMS").unwrap(),
                ibcmd_restructure::service_cache::rows::REGISTRY
            ),
            packed(&params, ibcmd_restructure::service_cache::rows::REGISTRY)
        );
        for (name, rows) in &unrelated {
            assert_eq!(&restored.rows(name).unwrap(), rows);
        }
        drop(restored);
    }
}

#[test]
fn existing_event_subscription_change_preserves_registry_and_application_rows() {
    use ibcmd_filedb::{FileDb, TableDefinition};
    const SUBSCRIPTION: &str = "EventSubscriptions/CovEvent_OnWrite.xml";
    let definitions = |db: &FileDb| {
        db.tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect::<Vec<_>>()
    };
    let rows = |db: &mut FileDb, definitions: &[TableDefinition]| {
        definitions
            .iter()
            .filter(|table| {
                !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&table.name.as_str())
            })
            .map(|table| (table.name.clone(), db.rows(&table.name).unwrap()))
            .collect::<BTreeMap<_, _>>()
    };
    let packed_registry = |db: &mut FileDb| {
        let mut registry = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|row| {
                row.file_name
                    .eq_ignore_ascii_case(ibcmd_restructure::service_cache::rows::REGISTRY)
            })
            .collect::<Vec<_>>();
        registry.sort_by_key(|part| part.part_no);
        assert!(!registry.is_empty());
        registry
            .into_iter()
            .flat_map(|row| row.binary)
            .collect::<Vec<_>>()
    };
    for (version, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("own-event-subscription-edit");
        let source = dir.join("seed");
        let db = dir.join("base");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        let root = input.get_mut("Configuration.xml").unwrap();
        let xml = String::from_utf8(root.clone()).unwrap();
        assert_eq!(xml.matches("\t\t</ChildObjects>").count(), 1);
        *root = xml.replace("\t\t</ChildObjects>", "\t\t\t<CommonModule>CovHandlers</CommonModule>\r\n\t\t\t<EventSubscription>CovEvent_OnWrite</EventSubscription>\r\n\t\t\t<Document>CovRecorder</Document>\r\n\t\t</ChildObjects>").into_bytes();
        for path in [
            "CommonModules/CovHandlers.xml",
            "CommonModules/CovHandlers/Ext/Module.bsl",
            "Documents/CovRecorder.xml",
            SUBSCRIPTION,
        ] {
            input.insert(path.into(), fs::read(public.join(path)).unwrap());
        }
        for (path, bytes) in input {
            let path = source.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        let mut data: std::ffi::OsString = "--data=".into();
        data.push(dir.join("data"));
        let command = |name: &str, extra: &[std::ffi::OsString]| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                name.into(),
                db_path(&db),
                platform.clone(),
                data.clone(),
            ];
            args.extend(extra.iter().cloned());
            run_without_platform(&args)
        };
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            platform.clone(),
            data.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        let apply = || command("apply", &["--force".into(), "--dynamic=disable".into()]);
        ok(&command("import", &[source.into_os_string()]));
        ok(&apply());
        let edit = dir.join("edit");
        ok(&command("export", &[edit.clone().into_os_string()]));
        let path = edit.join(SUBSCRIPTION);
        let before = fs::read_to_string(&path).unwrap();
        assert_eq!(before.matches("<Event>OnWrite</Event>").count(), 1);
        fs::write(
            &path,
            before.replace("<Event>OnWrite</Event>", "<Event>BeforeWrite</Event>"),
        )
        .unwrap();
        let mut active = FileDb::open(&db).unwrap();
        let schema = definitions(&active);
        let application_data = rows(&mut active, &schema);
        let registry = packed_registry(&mut active);
        let original_config = active.config_rows("CONFIG").unwrap();
        drop(active);
        ok(&command("import", &[edit.clone().into_os_string()]));
        let mut pending = FileDb::open(&db).unwrap();
        assert_eq!(pending.config_rows("CONFIG").unwrap(), original_config);
        assert_eq!(packed_registry(&mut pending), registry);
        assert_eq!(rows(&mut pending, &schema), application_data);
        assert!(!pending.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(pending);
        let mut locked = ibcmd_filedb::open_for_write(&db).unwrap();
        let snapshot = ibcmd_config_apply::snapshot::file::read(&mut locked)
            .unwrap()
            .configuration;
        let profile = if version == "8.3.27.2214" {
            ibcmd_config_apply::restructure::bootstrap::BootstrapProfile::Platform83
        } else {
            ibcmd_config_apply::restructure::bootstrap::BootstrapProfile::Platform85
        };
        let verdict = ibcmd_config_apply::portable::check_change(&snapshot, profile).unwrap();
        assert!(
            verdict.is_conclusive() && !verdict.needs_restructuring,
            "{verdict:?}"
        );
        let projection =
            ibcmd_config_apply::portable::project_root_registry_stage(&snapshot, profile).unwrap();
        assert_eq!(projection.registry.modified.len(), 1);
        let change = &projection.registry.modified[0];
        assert_eq!(change.before.kind, "EventSubscription");
        assert!(
            change.descriptor_changed && !change.body_changed && !change.registry_header_changed
        );
        assert_eq!(projection.registry.registry.bytes, registry);
        assert_eq!(
            projection.source_fingerprint(),
            snapshot.fingerprint().unwrap()
        );
        drop(locked);
        ok(&apply());
        let mut applied = FileDb::open(&db).unwrap();
        assert_eq!(definitions(&applied), schema);
        assert_eq!(rows(&mut applied, &schema), application_data);
        assert_eq!(packed_registry(&mut applied), registry);
        assert!(applied.config_rows("CONFIGSAVE").unwrap().is_empty());
        drop(applied);
        let readback = dir.join("readback");
        ok(&command("export", &[readback.clone().into_os_string()]));
        assert_same_tree(&edit, &readback, &["ConfigDumpInfo.xml"]);
        ok(&command("import", &[readback.into_os_string()]));
        ok(&apply());
        let final_export = dir.join("repeat-export");
        ok(&command("export", &[final_export.clone().into_os_string()]));
        assert_same_tree(&edit, &final_export, &["ConfigDumpInfo.xml"]);
        let mut repeated = FileDb::open(&db).unwrap();
        assert_eq!(definitions(&repeated), schema);
        assert_eq!(rows(&mut repeated, &schema), application_data);
        assert_eq!(packed_registry(&mut repeated), registry);
        assert!(repeated.config_rows("CONFIGSAVE").unwrap().is_empty());
    }
}

#[test]
fn existing_registry_leaf_membership_inserts_and_removes_exact_registry_records() {
    use ibcmd_filedb::FileDb;
    use ibcmd_restructure_engine::restructure::bootstrap::BootstrapProfile;
    let data_census = |db: &mut FileDb| {
        let names = db
            .tables()
            .map(|table| table.name.clone())
            .filter(|name| !["CONFIG", "CONFIGSAVE", "PARAMS", "FILES"].contains(&name.as_str()))
            .collect::<Vec<_>>();
        names
            .into_iter()
            .map(|name| (name.clone(), db.rows(&name).unwrap()))
            .collect::<BTreeMap<_, _>>()
    };
    for (version, fixture, profile, kind, name, relative) in [
        (
            "8.3.27.2214",
            "empty-xml-8.3.27",
            BootstrapProfile::Platform83,
            "EventSubscription",
            "CovEvent_OnWrite",
            "EventSubscriptions/CovEvent_OnWrite.xml",
        ),
        (
            "8.5.1.1529",
            "empty-xml-8.5.1",
            BootstrapProfile::Platform85,
            "EventSubscription",
            "CovEvent_OnWrite",
            "EventSubscriptions/CovEvent_OnWrite.xml",
        ),
        (
            "8.5.1.1529",
            "empty-xml-8.5.1",
            BootstrapProfile::Platform85,
            "PaletteColor",
            "CovTemplate",
            "PaletteColors/CovTemplate.xml",
        ),
    ] {
        let dir = scratch("own-root-leaf-membership");
        let seed = dir.join("seed");
        let db = dir.join("base");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        let root = input.get_mut("Configuration.xml").unwrap();
        let xml = String::from_utf8(root.clone()).unwrap();
        assert_eq!(xml.matches("\t\t</ChildObjects>").count(), 1);
        *root=xml.replace("\t\t</ChildObjects>","\t\t\t<CommonModule>CovHandlers</CommonModule>\r\n\t\t\t<Document>CovRecorder</Document>\r\n\t\t</ChildObjects>").into_bytes();
        for path in [
            "CommonModules/CovHandlers.xml",
            "CommonModules/CovHandlers/Ext/Module.bsl",
            "Documents/CovRecorder.xml",
        ] {
            input.insert(path.into(), fs::read(public.join(path)).unwrap());
        }
        for (relative, bytes) in input {
            let path = seed.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        let mut state: std::ffi::OsString = "--data=".into();
        state.push(dir.join("data"));
        let command = |name: &str, extra: &[std::ffi::OsString]| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                name.into(),
                db_path(&db),
                platform.clone(),
                state.clone(),
            ];
            args.extend(extra.iter().cloned());
            run_without_platform(&args)
        };
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            platform.clone(),
            state.clone(),
            "--locale=en_US".into(),
            "--create-database".into(),
        ]));
        let apply = || command("apply", &["--force".into(), "--dynamic=disable".into()]);
        ok(&command("import", &[seed.into_os_string()]));
        ok(&apply());
        let initial = dir.join("initial");
        ok(&command("export", &[initial.clone().into_os_string()]));
        let original = files(&initial);
        let mut old_db = FileDb::open(&db).unwrap();
        let before = data_census(&mut old_db);
        drop(old_db);
        let read_snapshot = || {
            let mut session = ibcmd_filedb::open_for_write(&db).unwrap();
            ibcmd_config_apply::snapshot::file::read(&mut session)
                .unwrap()
                .configuration
        };
        let before_snapshot = read_snapshot();
        let has_palette_feature =
            |snapshot: &ibcmd_config_apply::snapshot::ConfigurationSnapshot| {
                use ibcmd_restructure::configuration_service::{
                    inflate_complete_row, parse_version_plain,
                };
                let mut parts = snapshot
                    .staged
                    .iter()
                    .filter(|row| row.name.eq_ignore_ascii_case("version"))
                    .collect::<Vec<_>>();
                if parts.is_empty() {
                    parts = snapshot
                        .active
                        .iter()
                        .filter(|row| row.name.eq_ignore_ascii_case("version"))
                        .collect();
                }
                parts.sort_by_key(|row| row.part);
                let packed = parts
                    .into_iter()
                    .flat_map(|row| row.bytes.iter().copied())
                    .collect::<Vec<_>>();
                let version = parse_version_plain(&inflate_complete_row(&packed).unwrap()).unwrap();
                let palette =
                    ibcmd_platform::feature_uuid(ibcmd_platform::FEATURE_PALETTE_COLORS).unwrap();
                version.features.iter().any(|feature| feature == palette)
            };
        assert!(!has_palette_feature(&before_snapshot));
        let registry = |snapshot: &ibcmd_config_apply::snapshot::ConfigurationSnapshot| {
            let mut parts = snapshot
                .params
                .iter()
                .filter(|r| {
                    r.name
                        .eq_ignore_ascii_case(ibcmd_restructure::service_cache::rows::REGISTRY)
                })
                .collect::<Vec<_>>();
            parts.sort_by_key(|r| r.part);
            parts
                .into_iter()
                .flat_map(|r| r.bytes.iter().copied())
                .collect::<Vec<_>>()
        };
        let before_registry = registry(&before_snapshot);
        let edit = dir.join("added");
        for (relative, bytes) in &original {
            if relative != "ConfigDumpInfo.xml" {
                let path = edit.join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
        }
        let root = edit.join("Configuration.xml");
        let xml = fs::read_to_string(&root).unwrap();
        let marker = "\t\t\t<Document>CovRecorder</Document>";
        assert_eq!(xml.matches(marker).count(), 1);
        fs::write(
            &root,
            xml.replace(
                marker,
                &format!("\t\t\t<{kind}>{name}</{kind}>\r\n{marker}"),
            ),
        )
        .unwrap();
        let target = edit.join(relative);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::copy(public.join(relative), target).unwrap();
        ok(&command("import", &[edit.clone().into_os_string()]));
        let staged = read_snapshot();
        if kind == "PaletteColor" {
            assert!(
                has_palette_feature(&staged),
                "introducing PaletteColor must publish its version feature"
            );
        }
        let projection =
            ibcmd_config_apply::portable::project_root_registry_stage(&staged, profile).unwrap();
        assert_eq!(projection.registry.added.len(), 1);
        assert!(projection.registry.removed.is_empty());
        assert_eq!(projection.registry.added[0].kind, kind);
        assert_ne!(projection.registry.registry.bytes, before_registry);
        assert_eq!(staged.active, before_snapshot.active);
        assert_eq!(staged.params, before_snapshot.params);
        ok(&apply());
        let applied = read_snapshot();
        if kind == "PaletteColor" {
            assert!(has_palette_feature(&applied));
        }
        assert_eq!(registry(&applied), projection.registry.registry.bytes);
        assert!(applied.staged.is_empty());
        assert_eq!(applied.published_schema, before_snapshot.published_schema);
        assert_eq!(applied.schema_storage, before_snapshot.schema_storage);
        let mut applied_db = FileDb::open(&db).unwrap();
        assert_eq!(data_census(&mut applied_db), before);
        drop(applied_db);
        let added_export = dir.join("added-export");
        ok(&command("export", &[added_export.clone().into_os_string()]));
        assert_same_tree(&edit, &added_export, &["ConfigDumpInfo.xml"]);
        ok(&command("import", &[initial.clone().into_os_string()]));
        let removed = read_snapshot();
        let projection =
            ibcmd_config_apply::portable::project_root_registry_stage(&removed, profile).unwrap();
        assert_eq!(projection.registry.removed.len(), 1);
        assert!(projection.registry.added.is_empty());
        assert_eq!(projection.registry.registry.bytes, before_registry);
        ok(&apply());
        let final_snapshot = read_snapshot();
        assert!(!has_palette_feature(&final_snapshot));
        assert_eq!(registry(&final_snapshot), before_registry);
        assert!(final_snapshot.staged.is_empty());
        assert_eq!(
            final_snapshot.published_schema,
            before_snapshot.published_schema
        );
        assert_eq!(
            final_snapshot.schema_storage,
            before_snapshot.schema_storage
        );
        let mut final_db = FileDb::open(&db).unwrap();
        assert_eq!(data_census(&mut final_db), before);
        drop(final_db);
        let export = dir.join("removed-export");
        ok(&command("export", &[export.clone().into_os_string()]));
        assert_same_tree(&initial, &export, &["ConfigDumpInfo.xml"]);
        let before_repeat = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before_repeat);
    }
}

#[test]
fn existing_file_style_change_roundtrips_on_both_exact_profiles_without_platform_tools() {
    use ibcmd_filedb::{ConfigRow, FileDb, TableDefinition};
    const STYLE: &str = "CovErpParityStyle";
    const STYLE_BODY: &str = "c5303380-eb13-5fd9-9c2d-021e4d6c7df9.0";
    const BODY_PATH: &str = "Styles/CovErpParityStyle/Ext/Style.xml";
    let style_rows = |rows: &[ConfigRow]| {
        let mut parts = rows
            .iter()
            .filter(|r| r.file_name == STYLE_BODY)
            .cloned()
            .collect::<Vec<_>>();
        parts.sort_by_key(|row| row.part_no);
        assert!(!parts.is_empty());
        let packed = parts
            .iter()
            .flat_map(|row| row.binary.iter().copied())
            .collect::<Vec<_>>();
        for (index, row) in parts.iter().enumerate() {
            assert_eq!(row.part_no as usize, index);
            assert_eq!(row.data_size as usize, packed.len());
        }
        (parts, ibcmd_module_blob::inflate_raw(&packed).unwrap())
    };
    let other_config = |rows: Vec<ConfigRow>| {
        rows.into_iter()
            .filter(|row| {
                row.file_name != STYLE_BODY
                    && !row.file_name.eq_ignore_ascii_case("versions")
                    && !row.file_name.eq_ignore_ascii_case("deleted")
            })
            .map(|row| ((row.file_name.clone(), row.part_no), row))
            .collect::<BTreeMap<_, _>>()
    };
    let definitions = |db: &FileDb| {
        db.tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .map(|definition| (definition.name.clone(), definition))
            .collect::<BTreeMap<_, _>>()
    };
    let stable_rows = |db: &mut FileDb, tables: &BTreeMap<String, TableDefinition>| {
        tables
            .keys()
            .filter(|name| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&name.as_str()))
            .map(|name| {
                (
                    name.clone(),
                    db.rows(name).unwrap_or_else(|e| panic!("{name}: {e}")),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };

    for (version, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("own-style-change");
        let source = dir.join("source");
        let db = dir.join("base");
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        let configuration = input.get_mut("Configuration.xml").unwrap();
        *configuration=String::from_utf8(configuration.clone()).unwrap().replace(
            "\t\t</ChildObjects>",
            &format!("\t\t\t<StyleItem>CovStyleColorTomato</StyleItem>\r\n\t\t\t<Style>{STYLE}</Style>\r\n\t\t\t<Style>CovTemplate</Style>\r\n\t\t</ChildObjects>"),
        ).into_bytes();
        for path in [
            "Styles/CovTemplate.xml",
            "Styles/CovErpParityStyle.xml",
            "StyleItems/CovStyleColorTomato.xml",
            BODY_PATH,
        ] {
            input.insert(path.to_owned(), fs::read(public.join(path)).unwrap());
        }
        let original = input[BODY_PATH].clone();
        for (path, bytes) in input {
            let file = source.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, bytes).unwrap();
        }
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&db),
            platform.clone(),
            "--create-database".into(),
        ]));
        let import = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(&db),
                platform.clone(),
                source.clone().into_os_string(),
            ])
        };
        let apply = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&db),
                platform.clone(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let export = |out: &Path| {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "export".into(),
                db_path(&db),
                platform.clone(),
                out.to_owned().into_os_string(),
            ])
        };
        ok(&import());
        ok(&apply());
        let first_export = dir.join("baseline");
        ok(&export(&first_export));
        assert_eq!(
            fs::read(first_export.join(BODY_PATH)).unwrap(),
            original,
            "{version} initial canonical Style body"
        );
        let mut active = FileDb::open(&db).unwrap();
        let before_config = active.config_rows("CONFIG").unwrap();
        let (_, before_style) = style_rows(&before_config);
        let before_params = active.config_rows("PARAMS").unwrap();
        let before_definitions = definitions(&active);
        let before_data = stable_rows(&mut active, &before_definitions);
        drop(active);

        // #111111 -> #121212 is an exact RGB value change in the same
        // independently generated canonical public body (symmetric RGB/BGR).
        let changed = String::from_utf8(original)
            .unwrap()
            .replace("#111111", "#121212")
            .into_bytes();
        let before_plain = String::from_utf8(before_style).unwrap();
        assert_eq!(before_plain.matches("1118481").count(), 1);
        let expected = before_plain.replace("1118481", "1184274").into_bytes();
        fs::write(source.join(BODY_PATH), &changed).unwrap();
        ok(&import());
        let mut staged = FileDb::open(&db).unwrap();
        let valid_stage = staged.config_rows("CONFIGSAVE").unwrap();
        let (expected_parts, plain) = style_rows(&valid_stage);
        assert_eq!(plain, expected, "{version} raw staged body");
        assert_eq!(staged.config_rows("CONFIG").unwrap(), before_config);
        drop(staged);
        let root_id = ibcmd_restructure::configuration_service::parse_root_plain(
            &ibcmd_module_blob::inflate_raw(
                &before_config
                    .iter()
                    .find(|r| r.file_name == "root")
                    .unwrap()
                    .binary,
            )
            .unwrap(),
        )
        .unwrap()
        .configuration_uuid;
        let mut expected_other = other_config(before_config.clone());
        for row in &valid_stage {
            if row.file_name.eq_ignore_ascii_case("deleted") {
                assert!(
                    ibcmd_module_blob::parse_deleted_plain(
                        &ibcmd_module_blob::inflate_raw(&row.binary).unwrap()
                    )
                    .unwrap()
                    .is_empty()
                );
                continue;
            }
            if row.file_name == STYLE_BODY || row.file_name.eq_ignore_ascii_case("versions") {
                continue;
            }
            let key = (row.file_name.clone(), row.part_no);
            let prior = expected_other.get(&key).unwrap();
            if prior.binary != row.binary {
                // A body-only full XML import can restamp the Configuration
                // generator footer. Independently applied native controls
                // show this exact unsigned non-semantic field, not an
                // arbitrary descriptor rewrite.
                use ibcmd_metadata_model::metadata_model::{
                    brace::parse_row_strict,
                    root::export::{
                        configuration_descriptor_footer, unsigned_configuration_footer,
                    },
                };
                assert_eq!(
                    row.file_name, root_id,
                    "{version} unrelated Config body changed"
                );
                let old = parse_row_strict(&ibcmd_module_blob::inflate_raw(&prior.binary).unwrap())
                    .unwrap();
                let new = parse_row_strict(&ibcmd_module_blob::inflate_raw(&row.binary).unwrap())
                    .unwrap();
                let (old_prefix, old_footer) = configuration_descriptor_footer(&old).unwrap();
                let (new_prefix, new_footer) = configuration_descriptor_footer(&new).unwrap();
                assert!(
                    old_prefix == new_prefix,
                    "{version} Configuration fields changed"
                );
                assert!(
                    unsigned_configuration_footer(old_footer).is_some()
                        && unsigned_configuration_footer(new_footer).is_some()
                );
            }
            assert_eq!(row.attributes, prior.attributes);
            expected_other.insert(key, row.clone());
        }

        // A known changed row with a corrupted frame must not be published,
        // even if a caller bypasses the source compiler and stages it directly.
        let mut corrupt_stage = valid_stage.clone();
        let body_parts = corrupt_stage
            .iter_mut()
            .filter(|r| r.file_name == STYLE_BODY)
            .collect::<Vec<_>>();
        assert_eq!(body_parts.len(), 1);
        let body = body_parts.into_iter().next().unwrap();
        body.binary.push(0);
        body.data_size += 1;
        ibcmd_filedb::replace_config_table(&db, "CONFIGSAVE", &corrupt_stage).unwrap();
        let backup = ibcmd_filedb::backup_file(&db);
        let broken_db = fs::read(db.join("1Cv8.1CD")).unwrap();
        let broken_backup = fs::read(&backup).unwrap();
        let refused = apply();
        assert!(
            !refused.status.success(),
            "{version} admitted trailing Style frame"
        );
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains("Style"),
            "{version} unexpected refusal: {}",
            String::from_utf8_lossy(&refused.stderr)
        );
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), broken_db);
        assert_eq!(fs::read(&backup).unwrap(), broken_backup);
        ibcmd_filedb::replace_config_table(&db, "CONFIGSAVE", &valid_stage).unwrap();

        let previous_clock = before_params
            .iter()
            .find(|row| {
                row.file_name
                    .eq_ignore_ascii_case(ibcmd_restructure::service_cache::SI_VERSIONS)
            })
            .unwrap()
            .modified;
        if ibcmd_filedb::Timestamp::now_utc() <= previous_clock {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        let before_apply = fs::read(db.join("1Cv8.1CD")).unwrap();
        ok(&apply());
        assert_eq!(fs::read(&backup).unwrap(), before_apply);
        let mut applied = FileDb::open(&db).unwrap();
        let applied_config = applied.config_rows("CONFIG").unwrap();
        let (promoted, plain) = style_rows(&applied_config);
        assert_eq!(plain, expected);
        assert_eq!(
            promoted, expected_parts,
            "{version} exact complete row promotion"
        );
        assert!(
            applied_config
                .iter()
                .all(|r| !r.file_name.eq_ignore_ascii_case("deleted"))
        );
        assert!(
            other_config(applied_config) == expected_other,
            "{version} existing Config rows were not preserved/promoted exactly"
        );
        assert!(applied.config_rows("CONFIGSAVE").unwrap().is_empty());
        assert_module_only_service_epoch(&before_params, &applied.config_rows("PARAMS").unwrap());
        assert_eq!(definitions(&applied), before_definitions);
        assert_eq!(stable_rows(&mut applied, &before_definitions), before_data);
        drop(applied);

        let out = dir.join("after");
        ok(&export(&out));
        assert_eq!(
            fs::read(out.join(BODY_PATH)).unwrap(),
            changed,
            "{version} canonical edited body"
        );
        let mut expected_tree = files(&first_export);
        expected_tree.insert(BODY_PATH.to_owned(), changed);
        expected_tree.remove("ConfigDumpInfo.xml");
        let mut actual_tree = files(&out);
        actual_tree.remove("ConfigDumpInfo.xml");
        assert_eq!(
            actual_tree, expected_tree,
            "{version} entire canonical export"
        );
        let settled = fs::read(db.join("1Cv8.1CD")).unwrap();
        let settled_backup = fs::read(&backup).unwrap();
        ok(&apply());
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), settled);
        assert_eq!(fs::read(&backup).unwrap(), settled_backup);
    }
}

#[test]
fn existing_file_style_membership_and_optional_body_roundtrip_on_both_profiles() {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row, service_cache::rows::REGISTRY,
    };
    const STYLE: &str = "Styles/CovErpParityStyle.xml";
    const BODY: &str = "Styles/CovErpParityStyle/Ext/Style.xml";
    const OWNER: &str = "c5303380-eb13-5fd9-9c2d-021e4d6c7df9";
    let registry = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(REGISTRY))
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| row.part_no);
        let packed = rows
            .into_iter()
            .flat_map(|row| row.binary)
            .collect::<Vec<_>>();
        inflate_complete_row(&packed).unwrap()
    };
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|def| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&def.name.as_str()))
            .map(|def| (def.name.clone(), db.rows(&def.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    for (version, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("own-style-membership");
        let base = dir.join("base");
        let source = dir.join("source");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        let config = String::from_utf8(input["Configuration.xml"].clone()).unwrap();
        input.insert("Configuration.xml".into(), config.replace("\t\t</ChildObjects>", "\t\t\t<StyleItem>CovStyleColorTomato</StyleItem>\r\n\t\t\t<Style>CovTemplate</Style>\r\n\t\t</ChildObjects>").into_bytes());
        for relative in [
            "StyleItems/CovStyleColorTomato.xml",
            "Styles/CovTemplate.xml",
        ] {
            input.insert(relative.into(), fs::read(public.join(relative)).unwrap());
        }
        let write = |root: &Path, values: &BTreeMap<String, Vec<u8>>| {
            for (relative, bytes) in values {
                let file = root.join(relative);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, bytes).unwrap();
            }
        };
        write(&source, &input);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.to_owned().into_os_string());
            }
            run_without_platform(&args)
        };
        ok(&run("import", Some(&source)));
        ok(&run("apply", None));
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        let before_registry = registry(&base);
        let before_physical = physical(&base);
        let mut original = files(&baseline);
        original.remove("ConfigDumpInfo.xml");
        let mut with_style = original.clone();
        let config = String::from_utf8(original["Configuration.xml"].clone()).unwrap();
        let needle = "\t\t\t<Style>CovTemplate</Style>\r\n";
        assert_eq!(config.matches(needle).count(), 1);
        with_style.insert(
            "Configuration.xml".into(),
            config
                .replace(
                    needle,
                    &format!("\t\t\t<Style>CovErpParityStyle</Style>\r\n{needle}"),
                )
                .into_bytes(),
        );
        with_style.insert(STYLE.into(), fs::read(public.join(STYLE)).unwrap());
        with_style.insert(BODY.into(), fs::read(public.join(BODY)).unwrap());
        let mut no_body = with_style.clone();
        no_body.remove(BODY);
        let mut no_style = original.clone();
        no_style.insert(
            "Configuration.xml".into(),
            config.replace(needle, "").into_bytes(),
        );
        no_style.remove("Styles/CovTemplate.xml");
        let mut added_registry = None;
        for (number, (expected, has_style, has_body)) in [
            (&with_style, true, true),
            (&no_body, true, false),
            (&with_style, true, true),
            (&original, false, false),
            (&no_style, false, false),
            (&original, false, false),
        ]
        .into_iter()
        .enumerate()
        {
            let edit = dir.join(format!("edit-{number}"));
            write(&edit, expected);
            ok(&run("import", Some(&edit)));
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{version} Style lifecycle step {number}: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            let mut db = FileDb::open(&base).unwrap();
            let rows = db.config_rows("CONFIG").unwrap();
            assert_eq!(
                rows.iter()
                    .any(|row| row.file_name.eq_ignore_ascii_case(OWNER)),
                has_style
            );
            assert_eq!(
                rows.iter()
                    .any(|row| row.file_name.eq_ignore_ascii_case(&format!("{OWNER}.0"))),
                has_body
            );
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            drop(db);
            assert_eq!(physical(&base), before_physical);
            let active_registry = registry(&base);
            match number {
                0 => {
                    assert_ne!(active_registry, before_registry);
                    added_registry = Some(active_registry);
                }
                1 | 2 => assert_eq!(&active_registry, added_registry.as_ref().unwrap()),
                3 | 5 => assert_eq!(active_registry, before_registry),
                4 => assert_ne!(active_registry, before_registry),
                _ => unreachable!(),
            }
            let exported = dir.join(format!("readback-{number}"));
            ok(&run("export", Some(&exported)));
            let mut actual = files(&exported);
            actual.remove("ConfigDumpInfo.xml");
            assert_eq!(
                &actual, expected,
                "{version} Style lifecycle source step {number}"
            );
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn existing_file_common_template_optional_body_cycle_on_both_exact_profiles() {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row, service_cache::rows::REGISTRY,
    };
    const TEMPLATES: [&str; 3] = [
        "CovEnglishComposition",
        "CovGraphicalSchemaBody",
        "CovMxlFontValue06",
    ];
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|def| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&def.name.as_str()))
            .map(|def| (def.name.clone(), db.rows(&def.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    let registry = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(REGISTRY))
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| row.part_no);
        inflate_complete_row(
            &rows
                .into_iter()
                .flat_map(|row| row.binary)
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    for (version, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("own-common-template-membership");
        let base = dir.join("base");
        let source = dir.join("source");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        let root = String::from_utf8(input["Configuration.xml"].clone()).unwrap();
        let members = TEMPLATES
            .iter()
            .map(|name| format!("\t\t\t<CommonTemplate>{name}</CommonTemplate>\r\n"))
            .collect::<String>();
        input.insert(
            "Configuration.xml".into(),
            root.replace(
                "\t\t</ChildObjects>",
                &format!("{members}\t\t</ChildObjects>"),
            )
            .into_bytes(),
        );
        for name in TEMPLATES {
            let relative = format!("CommonTemplates/{name}.xml");
            input.insert(relative.clone(), fs::read(public.join(relative)).unwrap());
        }
        let write = |root: &Path, values: &BTreeMap<String, Vec<u8>>| {
            for (relative, bytes) in values {
                let file = root.join(relative);
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, bytes).unwrap();
            }
        };
        write(&source, &input);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.to_owned().into_os_string());
            }
            run_without_platform(&args)
        };
        ok(&run("import", Some(&source)));
        ok(&run("apply", None));
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        let before_registry = registry(&base);
        let before_physical = physical(&base);
        let mut empty = files(&baseline);
        empty.remove("ConfigDumpInfo.xml");
        let mut populated = empty.clone();
        for name in TEMPLATES {
            let relative = format!("CommonTemplates/{name}/Ext/Template.xml");
            populated.insert(relative.clone(), fs::read(public.join(relative)).unwrap());
        }
        let mut graphical = empty.clone();
        let graphical_body = "CommonTemplates/CovGraphicalSchemaBody/Ext/Template.xml";
        graphical.insert(graphical_body.to_owned(), populated[graphical_body].clone());
        let mut removed = empty.clone();
        let config = String::from_utf8(empty["Configuration.xml"].clone()).unwrap();
        assert_eq!(config.matches(&members).count(), 1);
        removed.insert(
            "Configuration.xml".into(),
            config.replace(&members, "").into_bytes(),
        );
        for name in TEMPLATES {
            removed.remove(&format!("CommonTemplates/{name}.xml"));
        }
        for (number, (expected, has_members)) in [
            (&graphical, true),
            (&empty, true),
            (&graphical, true),
            (&removed, false),
            (&graphical, true),
            (&populated, true),
            (&empty, true),
        ]
        .into_iter()
        .enumerate()
        {
            let edit = dir.join(format!("edit-{number}"));
            write(&edit, expected);
            ok(&run("import", Some(&edit)));
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{version} CommonTemplate lifecycle step {number}: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            let mut db = FileDb::open(&base).unwrap();
            let rows = db.config_rows("CONFIG").unwrap();
            for name in TEMPLATES {
                let descriptor =
                    fs::read(public.join(format!("CommonTemplates/{name}.xml"))).unwrap();
                let owner = ibcmd_metadata_blob::parse_simple_metadata_xml_properties(&descriptor)
                    .unwrap()
                    .uuid;
                assert_eq!(
                    rows.iter()
                        .any(|r| r.file_name.eq_ignore_ascii_case(&owner)),
                    has_members
                );
                assert_eq!(
                    rows.iter()
                        .any(|r| r.file_name.eq_ignore_ascii_case(&format!("{owner}.0"))),
                    expected.contains_key(&format!("CommonTemplates/{name}/Ext/Template.xml"))
                );
            }
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            drop(db);
            assert_eq!(physical(&base), before_physical);
            if has_members {
                assert_eq!(registry(&base), before_registry);
            } else {
                assert_ne!(registry(&base), before_registry);
            }
            let exported = dir.join(format!("readback-{number}"));
            ok(&run("export", Some(&exported)));
            let mut actual = files(&exported);
            actual.remove("ConfigDumpInfo.xml");
            let mut canonical = expected.clone();
            let dcs = "CommonTemplates/CovEnglishComposition/Ext/Template.xml";
            let context = ibcmd_xml::dcs_parameters::configuration_import_context(
                &canonical["Configuration.xml"],
            )
            .unwrap();
            if let Some(body) = canonical.get_mut(dcs) {
                *body =
                    ibcmd_xml::dcs_parameters::normalize_native_schema_import(body, context, false)
                        .unwrap();
            }
            assert_eq!(
                actual, canonical,
                "{version} CommonTemplate source step {number}"
            );
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn existing_file_common_picture_optional_body_cycle_on_both_profiles() {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row, service_cache::rows::REGISTRY,
    };
    const DESCRIPTOR: &str = "CommonPictures/CovTemplate.xml";
    const BODY: &str = "CommonPictures/CovTemplate/Ext/Picture.xml";
    const IMAGE: &str = "CommonPictures/CovTemplate/Ext/Picture/Picture.png";
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|t| TableDefinition {
                name: t.name.clone(),
                fields: t.fields.clone(),
                indexes: t.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|d| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&d.name.as_str()))
            .map(|d| (d.name.clone(), db.rows(&d.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    let registry = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|r| r.file_name.eq_ignore_ascii_case(REGISTRY))
            .collect::<Vec<_>>();
        rows.sort_by_key(|r| r.part_no);
        inflate_complete_row(&rows.into_iter().flat_map(|r| r.binary).collect::<Vec<_>>()).unwrap()
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let png=fs::read(repo.join("tests/fixtures/1c-fixtures/coverage/8.3.27.2214/corpus-graphical-schema-image/input/bodies/pixel.png")).unwrap();
    for (version, fixture, dialect) in [
        ("8.3.27.2214", "empty-xml-8.3.27", "2.20"),
        ("8.5.1.1529", "empty-xml-8.5.1", "2.21"),
    ] {
        let dir = scratch("own-common-picture-membership");
        let base = dir.join("base");
        let source = dir.join("source");
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        let public = repo
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let descriptor = fs::read(public.join(DESCRIPTOR)).unwrap();
        let owner = ibcmd_metadata_blob::parse_simple_metadata_xml_properties(&descriptor)
            .unwrap()
            .uuid;
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        let config = String::from_utf8(input["Configuration.xml"].clone()).unwrap();
        let member = "\t\t\t<CommonPicture>CovTemplate</CommonPicture>\r\n";
        input.insert(
            "Configuration.xml".into(),
            config
                .replace(
                    "\t\t</ChildObjects>",
                    &format!("{member}\t\t</ChildObjects>"),
                )
                .into_bytes(),
        );
        input.insert(DESCRIPTOR.into(), descriptor);
        let write = |root: &Path, values: &BTreeMap<String, Vec<u8>>| {
            for (relative, bytes) in values {
                let path = root.join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
        };
        write(&source, &input);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.to_owned().into_os_string());
            }
            run_without_platform(&args)
        };
        ok(&run("import", Some(&source)));
        ok(&run("apply", None));
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        let old_registry = registry(&base);
        let old_physical = physical(&base);
        let mut empty = files(&baseline);
        empty.remove("ConfigDumpInfo.xml");
        let mut populated = empty.clone();
        let picture_xml = format!(
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<ExtPicture xmlns=\"http://v8.1c.ru/8.3/xcf/extrnprops\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"{dialect}\">\r\n\t<Picture>\r\n\t\t<xr:Abs>Picture.png</xr:Abs>\r\n\t\t<xr:LoadTransparent>false</xr:LoadTransparent>\r\n\t</Picture>\r\n</ExtPicture>"
        );
        populated.insert(BODY.into(), picture_xml.into_bytes());
        populated.insert(IMAGE.into(), png.clone());
        let mut transparent = populated.clone();
        let true_xml = String::from_utf8(populated[BODY].clone()).unwrap().replace(
            "<xr:LoadTransparent>false</xr:LoadTransparent>",
            "<xr:LoadTransparent>true</xr:LoadTransparent>",
        );
        transparent.insert(BODY.into(), true_xml.as_bytes().to_vec());
        let mut pixelated = transparent.clone();
        pixelated.insert(BODY.into(),true_xml.replace(
            "<xr:LoadTransparent>true</xr:LoadTransparent>\r\n",
            "<xr:LoadTransparent>true</xr:LoadTransparent>\r\n\t\t<xr:TransparentPixel x=\"0\" y=\"0\"/>\r\n",
        ).into_bytes());
        let mut removed = empty.clone();
        let config = String::from_utf8(empty["Configuration.xml"].clone()).unwrap();
        assert_eq!(config.matches(member).count(), 1);
        removed.insert(
            "Configuration.xml".into(),
            config.replace(member, "").into_bytes(),
        );
        removed.remove(DESCRIPTOR);
        for (i, (expected, member, body)) in [
            (&populated, true, true),
            (&transparent, true, true),
            (&pixelated, true, true),
            (&empty, true, false),
            (&transparent, true, true),
            (&removed, false, false),
            (&pixelated, true, true),
            (&empty, true, false),
        ]
        .into_iter()
        .enumerate()
        {
            let edit = dir.join(format!("edit-{i}"));
            write(&edit, expected);
            ok(&run("import", Some(&edit)));
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{version} CommonPicture lifecycle step {i}: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            let mut db = FileDb::open(&base).unwrap();
            let rows = db.config_rows("CONFIG").unwrap();
            assert_eq!(
                rows.iter()
                    .any(|r| r.file_name.eq_ignore_ascii_case(&owner)),
                member
            );
            assert_eq!(
                rows.iter()
                    .any(|r| r.file_name.eq_ignore_ascii_case(&format!("{owner}.0"))),
                body
            );
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            drop(db);
            assert_eq!(physical(&base), old_physical);
            if member {
                assert_eq!(registry(&base), old_registry);
            } else {
                assert_ne!(registry(&base), old_registry);
            }
            let out = dir.join(format!("readback-{i}"));
            ok(&run("export", Some(&out)));
            let mut actual = files(&out);
            actual.remove("ConfigDumpInfo.xml");
            assert_eq!(&actual, expected, "{version} CommonPicture XML step {i}");
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn existing_file_common_module_lifecycle_on_both_exact_profiles() {
    existing_file_common_resource_lifecycle(false, None);
}

#[test]
fn existing_file_common_form_lifecycle_on_both_exact_profiles() {
    existing_file_common_resource_lifecycle(true, None);
}

#[test]
fn existing_file_common_form_lifecycle_with_nodes_on_both_exact_profiles() {
    existing_file_common_resource_lifecycle(true, Some(false));
}

#[test]
fn existing_file_common_form_lifecycle_preserves_distributed_current_node_and_empty_register() {
    existing_file_common_resource_lifecycle(true, Some(true));
}

#[test]
fn existing_file_owned_managed_form_membership_on_both_exact_profiles() {
    existing_file_owned_managed_forms(false);
}

#[test]
fn existing_file_owned_nonpersistent_managed_forms_on_both_exact_profiles() {
    existing_file_owned_managed_forms(true);
}

fn existing_file_owned_managed_forms(nonpersistent: bool) {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        service_cache::{
            DB_NAMES,
            rows::{HELP_PROPS, REGISTRY, SYNONYMS},
        },
    };
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|def| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&def.name.as_str()))
            .map(|def| (def.name.clone(), db.rows(&def.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    let service = |base: &Path, name: &str| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        assert!(!rows.is_empty(), "missing {name}");
        rows.sort_by_key(|row| row.part_no);
        rows.into_iter()
            .flat_map(|row| row.binary)
            .collect::<Vec<_>>()
    };
    let write = |root: &Path, values: &BTreeMap<String, Vec<u8>>| {
        for (name, bytes) in values {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let owners = if nonpersistent {
        [
            (
                "Reports",
                "Report",
                "OwnedReportForm",
                "817af000-0000-4000-8000-000000000003",
            ),
            (
                "DataProcessors",
                "DataProcessor",
                "OwnedProcessingForm",
                "817af000-0000-4000-8000-000000000004",
            ),
        ]
    } else {
        [
            (
                "Catalogs",
                "Catalog",
                "OwnedCatalogForm",
                "817af000-0000-4000-8000-000000000001",
            ),
            (
                "Documents",
                "Document",
                "OwnedDocumentForm",
                "817af000-0000-4000-8000-000000000002",
            ),
        ]
    };
    for (profile, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-owned-managed-form");
        let public = repo
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        let donor = public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true");
        let donor_xml = fs::read_to_string(donor.with_extension("xml")).unwrap();
        let donor_body = if nonpersistent {
            fs::read_to_string(public.join("CommonForms/CovBoundButtonCheck_true/Ext/Form.xml"))
                .unwrap()
        } else {
            fs::read_to_string(donor.join("Ext/Form.xml")).unwrap()
        };
        let mut plain = files(&fixtures().join(fixture));
        plain.remove("ConfigDumpInfo.xml");
        let declarations = owners
            .iter()
            .map(|(_, family, _, _)| format!("\t\t\t<{family}>CovTemplate</{family}>\r\n"))
            .collect::<String>();
        let root = String::from_utf8(plain["Configuration.xml"].clone())
            .unwrap()
            .replace(
                "\t\t</ChildObjects>",
                &(declarations + "\t\t</ChildObjects>"),
            );
        plain.insert("Configuration.xml".into(), root.into_bytes());
        for &(folder, _, _, _) in &owners {
            let descriptor = format!("{folder}/CovTemplate.xml");
            plain.insert(
                descriptor.clone(),
                fs::read(public.join(descriptor)).unwrap(),
            );
        }
        let platform: std::ffi::OsString = format!("--platform={profile}").into();
        let base = dir.join("base");
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.as_os_str().to_owned());
            }
            run_without_platform(&args)
        };
        let start = dir.join("start");
        write(&start, &plain);
        ok(&run("import", Some(&start)));
        ok(&run("apply", None));
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        plain = files(&baseline);
        plain.remove("ConfigDumpInfo.xml");
        let before_physical = physical(&base);
        let before_names = service(&base, DB_NAMES);
        let caches = |base: &Path| {
            [REGISTRY, HELP_PROPS, SYNONYMS]
                .map(|name| inflate_complete_row(&service(base, name)).unwrap())
        };
        let before_caches = caches(&base);
        let mut added = plain.clone();
        for &(folder, family, form, id) in &owners {
            let default = if nonpersistent {
                "DefaultForm"
            } else {
                "DefaultObjectForm"
            };
            let parent_path = format!("{folder}/CovTemplate.xml");
            let owner_xml = String::from_utf8(plain[&parent_path].clone())
                .unwrap()
                .replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>\r\n\t\t\t<Form>{form}</Form>\r\n\t\t</ChildObjects>"),
                )
                .replace(
                    &format!("<{default}/>"),
                    &format!("<{default}>{family}.CovTemplate.Form.{form}</{default}>"),
                );
            assert_ne!(owner_xml.as_bytes(), plain[&parent_path]);
            added.insert(parent_path, owner_xml.into_bytes());
            let mut descriptor = donor_xml
                .replace("0bea80ba-0214-5714-8e41-451e8bbd69ea", id)
                .replace("CovOwnedScalarButtonCheck_true", form);
            if nonpersistent {
                descriptor = descriptor.replace(
                    "\t\t</Properties>",
                    "\t\t\t<ExtendedPresentation/>\r\n\t\t</Properties>",
                );
            }
            added.insert(
                format!("{folder}/CovTemplate/Forms/{form}.xml"),
                descriptor.into_bytes(),
            );
            let mut body = donor_body.replace(
                "CatalogObject.CovObservedOwner",
                &format!("{family}Object.CovTemplate"),
            );
            if family == "Document" {
                // Native 27 and 1529 materialize these defaults when a
                // managed form is bound to a Document object.
                body = body.replace(
                    "\t<UseForFoldersAndItems>Items</UseForFoldersAndItems>\r\n",
                    "\t<AutoTime>CurrentOrLast</AutoTime>\r\n\t<UsePostingMode>Auto</UsePostingMode>\r\n\t<RepostOnWrite>true</RepostOnWrite>\r\n",
                );
            }
            added.insert(
                format!("{folder}/CovTemplate/Forms/{form}/Ext/Form.xml"),
                body.into_bytes(),
            );
        }
        let mut edited = added.clone();
        let mut body_only = added.clone();
        let mut reference_only = added.clone();
        let mut bodyless = added.clone();
        for &(folder, family, form, _) in &owners {
            let (default, alternate) = if nonpersistent && family == "Report" {
                ("DefaultForm", "DefaultSettingsForm")
            } else if nonpersistent {
                ("DefaultForm", "AuxiliaryForm")
            } else {
                ("DefaultObjectForm", "DefaultChoiceForm")
            };
            let path = format!("{folder}/CovTemplate.xml");
            edited.insert(
                path.clone(),
                String::from_utf8(added[&path].clone())
                    .unwrap()
                    .replace(
                        &format!("<{default}>{family}.CovTemplate.Form.{form}</{default}>"),
                        &format!("<{default}/>"),
                    )
                    .replace(
                        &format!("<{alternate}/>"),
                        &format!("<{alternate}>{family}.CovTemplate.Form.{form}</{alternate}>"),
                    )
                    .into_bytes(),
            );
            reference_only.insert(path.clone(), edited[&path].clone());
            let path = format!("{folder}/CovTemplate/Forms/{form}.xml");
            let mut descriptor = String::from_utf8(added[&path].clone())
                .unwrap()
                .replace(
                    "<IncludeHelpInContents>false",
                    "<IncludeHelpInContents>true",
                )
                .replace(
                    "<v8:content>DeepForm</v8:content>",
                    "<v8:content>Changed form</v8:content>",
                );
            if nonpersistent {
                descriptor = descriptor.replace("<ExtendedPresentation/>", "<ExtendedPresentation>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>Form presentation</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</ExtendedPresentation>");
            }
            edited.insert(path.clone(), descriptor.into_bytes());
            let path = format!("{folder}/CovTemplate/Forms/{form}/Ext/Form.xml");
            edited.insert(
                path.clone(),
                String::from_utf8(added[&path].clone())
                    .unwrap()
                    .replace("\t\t\t<Check>true</Check>\r\n", "")
                    .into_bytes(),
            );
            body_only.insert(path.clone(), edited[&path].clone());
            assert!(bodyless.remove(&path).is_some());
        }
        use ibcmd_restructure::service_cache::OwnedFormRole::{Choice, Object};
        let mut added_caches: Option<[Vec<u8>; 3]> = None;
        for (index, (expected, member, present, role, original_registry)) in [
            (&added, true, true, Some(Object), true),
            (&body_only, true, true, Some(Object), true),
            (&added, true, true, Some(Object), true),
            (&reference_only, true, true, Some(Choice), true),
            (&edited, true, true, Some(Choice), false),
            (&added, true, true, Some(Object), true),
            (&bodyless, true, false, Some(Object), true),
            (&added, true, true, Some(Object), true),
            (&plain, false, false, None, false),
        ]
        .into_iter()
        .enumerate()
        {
            let source = dir.join(format!("edit-{index}"));
            write(&source, expected);
            let imported = run("import", Some(&source));
            assert!(
                imported.status.success(),
                "{profile}/{index} import: {}",
                String::from_utf8_lossy(&imported.stderr)
            );
            let stage = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), stage);
                panic!(
                    "{profile}/{index} apply: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            let out = dir.join(format!("out-{index}"));
            ok(&run("export", Some(&out)));
            let mut actual = files(&out);
            actual.remove("ConfigDumpInfo.xml");
            let delta = expected
                .keys()
                .chain(actual.keys())
                .filter(|key| expected.get(*key) != actual.get(*key))
                .collect::<BTreeSet<_>>();
            assert!(delta.is_empty(), "{profile}/{index}: {delta:?}");
            assert_eq!(physical(&base), before_physical);
            assert_eq!(service(&base, DB_NAMES), before_names);
            let mut db = FileDb::open(&base).unwrap();
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            let rows = db.config_rows("CONFIG").unwrap();
            for (_, _, _, id) in owners {
                assert_eq!(
                    rows.iter()
                        .any(|row| row.file_name.eq_ignore_ascii_case(id)),
                    member
                );
                assert_eq!(
                    rows.iter()
                        .any(|row| row.file_name.eq_ignore_ascii_case(&format!("{id}.0"))),
                    present
                );
            }
            drop(db);
            let current = caches(&base);
            if !member {
                assert_eq!(current, before_caches);
            } else {
                assert_ne!(current[0], before_caches[0]);
                assert_ne!(current[1], before_caches[1]);
                if nonpersistent && !original_registry {
                    use ibcmd_restructure_engine::restructure::caches::synonyms::{
                        EXTENDED_PRESENTATION_PROPERTY, PROPERTY_SECTIONS, Synonyms,
                    };
                    let synonyms = Synonyms::parse(&current[2]).unwrap();
                    let (_, section) = PROPERTY_SECTIONS
                        .iter()
                        .find(|(property, _)| *property == EXTENDED_PRESENTATION_PROPERTY)
                        .unwrap();
                    for (_, _, _, id) in owners {
                        assert!(
                            synonyms.sections[*section]
                                .entries
                                .iter()
                                .any(|(key, value)| key == id
                                    && value
                                        == &Synonyms::value(&[(
                                            "ru".into(),
                                            "Form presentation".into()
                                        )]))
                        );
                    }
                } else {
                    assert_eq!(current[2], before_caches[2]);
                }
                let help =
                    ibcmd_restructure_engine::restructure::caches::help_props::HelpProps::parse(
                        &current[1],
                    )
                    .unwrap();
                if nonpersistent {
                    use ibcmd_restructure_engine::restructure::caches::{
                        facts::ObjectFacts, help_props::HelpProps,
                    };
                    for (folder, family, _, _) in owners {
                        let owner = ibcmd_metadata_blob::parse_simple_metadata_xml_properties(
                            &expected[&format!("{folder}/CovTemplate.xml")],
                        )
                        .unwrap()
                        .uuid;
                        let mut parts = rows
                            .iter()
                            .filter(|row| row.file_name.eq_ignore_ascii_case(&owner))
                            .collect::<Vec<_>>();
                        parts.sort_by_key(|row| row.part_no);
                        let packed = parts
                            .into_iter()
                            .flat_map(|row| row.binary.iter().copied())
                            .collect::<Vec<_>>();
                        let tree = ibcmd_restructure::brace::parse_row_strict(
                            &inflate_complete_row(&packed).unwrap(),
                        )
                        .unwrap();
                        let expected_owner = HelpProps::nonpersistent_entry(
                            &ObjectFacts::parse(family, &tree).unwrap(),
                        )
                        .unwrap();
                        assert_eq!(
                            help.entries.iter().find(|entry| entry.key == owner),
                            Some(&expected_owner)
                        );
                    }
                }
                for (_, family, _, id) in owners {
                    let effective_role = role.map(|role| {
                        if !nonpersistent {
                            role
                        } else if role == Choice && family == "Report" {
                            ibcmd_restructure::service_cache::OwnedFormRole::ReportSettings
                        } else {
                            ibcmd_restructure::service_cache::OwnedFormRole::Report
                        }
                    });
                    assert_eq!(help.entries.iter().find(|entry|entry.key==id), effective_role.map(|role|ibcmd_restructure_engine::restructure::caches::help_props::HelpProps::owned_form_entry(id,role)).as_ref());
                }
                if let Some(first) = &added_caches {
                    assert_eq!(current[0] == first[0], original_registry);
                    assert_eq!(current[1] == first[1], role == Some(Object));
                } else {
                    added_caches = Some(current.clone());
                }
            }
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn retained_file_scheduled_job_runtime_lifecycle_on_both_exact_profiles() {
    retained_scheduled_job_lifecycle(false);
}

#[test]
fn retained_file_scheduled_job_xml_overlay_on_both_exact_profiles() {
    retained_scheduled_job_lifecycle(true);
}

#[test]
fn scheduled_job_schedule_file_lifecycle_on_both_exact_profiles_and_sources() {
    use ibcmd_filedb::{Cell, FileDb, Mutation, Row, open_for_write};
    use ibcmd_module_blob::v8_container::{
        V8Element, build_v8_container, make_v8_element_header, parse_v8_container,
    };
    use ibcmd_restructure::{
        brace::parse_row_strict,
        scheduled_jobs::{JobLayout, activation_payload_for_schedule, decode_schedule_body},
    };
    use sha2::{Digest, Sha256};
    let binary = Path::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    let hash = Sha256::digest(fs::read(binary).unwrap());
    let receipt = run_without_platform(&["build-info".into()]);
    ok(&receipt);
    let compiled: serde_json::Value = serde_json::from_slice(&receipt.stdout).unwrap();
    if let Some(expected) = option_env!("IBCMD_BUILD_COMMIT") {
        assert_eq!(compiled["commit"], expected);
    }
    if let Some(expected) = option_env!("IBCMD_BUILD_DIRTY") {
        assert_eq!(compiled["dirty"], expected.parse::<bool>().unwrap());
    }
    eprintln!(
        "ScheduledJob schedule CLI {} sha256={hash:x}",
        String::from_utf8_lossy(&receipt.stdout)
    );
    let descriptor = "ScheduledJobs/CovPredefined_true.xml";
    let module = "CommonModules/CovHandlers.xml";
    let body = "ScheduledJobs/CovPredefined_true/Ext/Schedule.xml";
    let schedule = |dialect: &str, period: u64| {
        format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<JobSchedule xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" version="{dialect}">
<Schedule BeginDate="0001-01-01" EndDate="0001-01-01" BeginTime="08:00:00" EndTime="17:00:00" CompletionTime="00:00:00" CompletionInterval="0" RepeatPeriodInDay="{period}" RepeatPause="0" WeekDayInMonth="0" DayInMonth="-1" WeeksPeriod="1" DaysRepeatPeriod="0">
<ent:WeekDays>6 7</ent:WeekDays><ent:Months>1 12</ent:Months>
<DetailedDailySchedules BeginDate="0001-01-01" EndDate="0001-01-01" BeginTime="10:00:00" EndTime="12:00:00" CompletionTime="00:00:00" CompletionInterval="0" RepeatPeriodInDay="30" RepeatPause="0" WeekDayInMonth="0" DayInMonth="0" WeeksPeriod="1" DaysRepeatPeriod="0"/>
</Schedule></JobSchedule>"#).into_bytes()
    };
    let logical = |xml: &[u8]| {
        decode_schedule_body(
            &ibcmd_metadata_blob::pack_schedule_blob_from_xml(xml)
                .unwrap()
                .blob,
        )
        .unwrap()
    };
    for (version, dialect, fixture) in [
        ("8.3.27.2214", "2.20", "empty-xml-8.3.27"),
        ("8.5.1.1529", "2.21", "empty-xml-8.5.1"),
    ] {
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        for xml_overlay in [false, true] {
            let dir = scratch("scheduled-job-schedule-retained");
            let base = dir.join("base");
            let platform: std::ffi::OsString = format!("--platform={version}").into();
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                db_path(&base),
                platform.clone(),
                "--create-database".into(),
            ]));
            let cli = |operation: &str, path: Option<&Path>| {
                let mut args = vec![
                    "infobase".into(),
                    "config".into(),
                    operation.into(),
                    db_path(&base),
                    platform.clone(),
                ];
                if operation == "apply" {
                    args.extend(["--dynamic=disable".into(), "--force".into()]);
                }
                if let Some(path) = path {
                    args.push(path.as_os_str().to_owned());
                }
                run_without_platform(&args)
            };
            let mut source = files(&fixtures().join(fixture));
            source.remove("ConfigDumpInfo.xml");
            let config=String::from_utf8(source["Configuration.xml"].clone()).unwrap().replace("</ChildObjects>","<CommonModule>CovHandlers</CommonModule><ScheduledJob>CovPredefined_true</ScheduledJob></ChildObjects>");
            source.insert("Configuration.xml".into(), config.into_bytes());
            source.insert(module.into(), fs::read(public.join(module)).unwrap());
            source.insert(
                descriptor.into(),
                fs::read(public.join(descriptor)).unwrap(),
            );
            source.insert(body.into(), schedule(dialect, 60));
            let sequence = std::cell::Cell::new(0usize);
            let stage = |source: &BTreeMap<String, Vec<u8>>, initial: bool| {
                let number = sequence.get();
                sequence.set(number + 1);
                let folder = dir.join(format!("source-{number}"));
                for (name, bytes) in source {
                    let path = folder.join(name);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, bytes).unwrap();
                }
                eprintln!("{version}/XML={xml_overlay}: schedule stage {number}");
                if xml_overlay && !initial {
                    return cli("import", Some(&folder));
                }
                let cf = dir.join(format!("schedule-{number}.cf"));
                let compiled = run_without_platform(&[
                    "cf".into(),
                    "bootstrap".into(),
                    "--base-free".into(),
                    platform.clone(),
                    folder.into_os_string(),
                    cf.clone().into_os_string(),
                ]);
                if !compiled.status.success() {
                    return compiled;
                }
                if xml_overlay {
                    let canonical = dir.join("initial-canonical");
                    let exported = run_without_platform(&[
                        "cf".into(),
                        "export".into(),
                        platform.clone(),
                        cf.into_os_string(),
                        canonical.clone().into_os_string(),
                    ]);
                    if !exported.status.success() {
                        return exported;
                    }
                    cli("import", Some(&canonical))
                } else {
                    cli("load", Some(&cf))
                }
            };
            ok(&stage(&source, true));
            ok(&cli("apply", None));
            let baseline = dir.join("baseline");
            ok(&cli("export", Some(&baseline)));
            source = files(&baseline);
            source.remove("ConfigDumpInfo.xml");
            assert_eq!(logical(&source[body]), logical(&schedule(dialect, 60)));
            let db = FileDb::open(&base).unwrap();
            let jobs = db
                .tables()
                .filter(|table| {
                    table
                        .name
                        .to_ascii_lowercase()
                        .starts_with(&format!("_{}", JobLayout::TABLE_KIND.to_ascii_lowercase()))
                })
                .map(|table| (table.name.clone(), table.fields.clone()))
                .collect::<Vec<_>>();
            drop(db);
            let [(table, fields)] = jobs.as_slice() else {
                panic!("exact one ScheduledJob relation")
            };
            let col = |name: &str| {
                fields
                    .iter()
                    .position(|field| field.name.eq_ignore_ascii_case(&format!("_{name}")))
                    .unwrap()
            };
            let read = || FileDb::open(&base).unwrap().rows(table).unwrap();
            let write = |rows: &[Row]| {
                let held = open_for_write(&base).unwrap();
                let snapshot = held.snapshot().unwrap();
                held.mutate_at_snapshot(&snapshot, &[Mutation::Rows { table, rows }])
                    .unwrap();
            };
            let activation = |row: &Row| {
                let Cell::Binary(bytes) = &row[col(JobLayout::ACTIVATION_CONDITION)] else {
                    panic!("activation binary")
                };
                let elements = parse_v8_container(bytes).unwrap();
                let [element] = elements.as_slice() else {
                    panic!("one typed activation")
                };
                let tree = parse_row_strict(&element.data).unwrap();
                tree.as_list().unwrap().last().unwrap().clone()
            };
            let initial = read();
            assert_eq!(initial.len(), 1);
            assert_eq!(activation(&initial[0]), logical(&source[body]));
            let canonical_body = String::from_utf8(source[body].clone()).unwrap();
            let with_period = |period: u64| {
                let changed = canonical_body.replace(
                    "RepeatPeriodInDay=\"60\"",
                    &format!("RepeatPeriodInDay=\"{period}\""),
                );
                assert_ne!(changed, canonical_body);
                changed.into_bytes()
            };
            let runtime_schedule = logical(&with_period(90));
            let runtime_bytes = build_v8_container(&[V8Element {
                name: JobLayout::ACTIVATION_STREAM_NAME.into(),
                header: make_v8_element_header(JobLayout::ACTIVATION_STREAM_NAME),
                data: activation_payload_for_schedule(&runtime_schedule).unwrap(),
            }])
            .unwrap();
            let mut custom = initial[0].clone();
            custom[col(JobLayout::ACTIVATION_CONDITION)] = Cell::Binary(runtime_bytes);
            custom[col("Description")] = Cell::String("Runtime override".into());
            let mut ordinary = custom.clone();
            ordinary[col(JobLayout::ID)] = Cell::Binary(vec![0x61; 16]);
            ordinary[col(JobLayout::PREDEFINED)] = Cell::Bool(false);
            write(&[custom.clone(), ordinary.clone()]);
            let same = |rows: &[Row]| {
                let actual = read();
                assert_eq!(actual.len(), rows.len());
                assert!(rows.iter().all(|row| actual.contains(row)));
            };
            let replacement = with_period(120);
            source.insert(body.into(), replacement);
            ok(&stage(&source, false));
            let mut wrong = ordinary.clone();
            wrong[col(JobLayout::ACTIVATION_CONDITION)] = Cell::Binary(vec![1, 2, 3]);
            write(&[custom.clone(), wrong]);
            let challenged = fs::read(base.join("1Cv8.1CD")).unwrap();
            assert!(!cli("apply", None).status.success());
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), challenged);
            write(&[custom.clone(), ordinary.clone()]);
            ok(&cli("apply", None));
            same(&[custom.clone(), ordinary.clone()]);
            source.remove(body).unwrap();
            ok(&stage(&source, false));
            ok(&cli("apply", None));
            same(&[custom.clone(), ordinary.clone()]);
            source.insert(body.into(), with_period(180));
            ok(&stage(&source, false));
            ok(&cli("apply", None));
            same(&[custom.clone(), ordinary.clone()]);
            let old = String::from_utf8(source[descriptor].clone()).unwrap();
            let off = old.replace(
                "<Predefined>true</Predefined>",
                "<Predefined>false</Predefined>",
            );
            assert_ne!(old, off);
            source.insert(descriptor.into(), off.into_bytes());
            ok(&stage(&source, false));
            ok(&cli("apply", None));
            same(std::slice::from_ref(&ordinary));
            source.insert(descriptor.into(), old.into_bytes());
            ok(&stage(&source, false));
            ok(&cli("apply", None));
            let final_rows = read();
            assert_eq!(final_rows.len(), 2);
            assert!(final_rows.contains(&ordinary));
            let seed = final_rows
                .iter()
                .find(|row| row[col(JobLayout::PREDEFINED)] == Cell::Bool(true))
                .unwrap();
            assert_eq!(activation(seed), logical(&source[body]));
            assert_ne!(seed[col(JobLayout::ID)], custom[col(JobLayout::ID)]);
            let final_source = dir.join("final");
            ok(&cli("export", Some(&final_source)));
            assert_eq!(
                logical(&fs::read(final_source.join(body)).unwrap()),
                logical(&source[body])
            );
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&cli("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
            let bad = String::from_utf8(source[body].clone()).unwrap().replace(
                "RepeatPause=\"0\"",
                "RepeatPause=\"0\" UnknownProperty=\"1\"",
            );
            source.insert(body.into(), bad.into_bytes());
            assert!(!stage(&source, false).status.success());
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
    assert_eq!(Sha256::digest(fs::read(binary).unwrap()), hash);
}

#[test]
fn scheduled_job_definition_file_lifecycle_on_both_exact_profiles_and_sources() {
    use ibcmd_filedb::{Cell, FileDb, Mutation, Row, open_for_write};
    use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
    use ibcmd_restructure::{
        initial::reference_storage_bytes, names::DbNames, scheduled_jobs::JobLayout,
        service_cache::DB_NAMES,
    };
    use sha2::{Digest, Sha256};
    let binary = Path::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    let hash = Sha256::digest(fs::read(binary).unwrap());
    let receipt = run_without_platform(&["build-info".into()]);
    ok(&receipt);
    let compiled: serde_json::Value = serde_json::from_slice(&receipt.stdout).unwrap();
    if let Some(expected) = option_env!("IBCMD_BUILD_COMMIT") {
        assert_eq!(compiled["commit"], expected);
    }
    if let Some(expected) = option_env!("IBCMD_BUILD_DIRTY") {
        assert_eq!(compiled["dirty"], expected.parse::<bool>().unwrap());
    }
    eprintln!(
        "ScheduledJob membership CLI {} sha256={hash:x}",
        String::from_utf8_lossy(&receipt.stdout)
    );
    let predefined = "ScheduledJobs/CovPredefined_true.xml";
    let ordinary = "ScheduledJobs/CovTemplate.xml";
    let module = "CommonModules/CovHandlers.xml";
    for (version, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let predefined_xml = fs::read(public.join(predefined)).unwrap();
        let ordinary_xml = fs::read(public.join(ordinary)).unwrap();
        let identity = |xml: &[u8]| {
            uuid::Uuid::parse_str(
                MetadataXml::parse(xml)
                    .unwrap()
                    .object()
                    .unwrap()
                    .attr("uuid")
                    .unwrap(),
            )
            .unwrap()
        };
        let predefined_id = identity(&predefined_xml);
        let ordinary_id = identity(&ordinary_xml);
        for xml_overlay in [false, true] {
            let dir = scratch("scheduled-job-definition-membership");
            let base = dir.join("base");
            let platform: std::ffi::OsString = format!("--platform={version}").into();
            ok(&run_without_platform(&[
                "infobase".into(),
                "create".into(),
                db_path(&base),
                platform.clone(),
                "--create-database".into(),
            ]));
            let cli = |operation: &str, path: Option<&Path>| {
                let mut args = vec![
                    "infobase".into(),
                    "config".into(),
                    operation.into(),
                    db_path(&base),
                    platform.clone(),
                ];
                if operation == "apply" {
                    args.extend(["--dynamic=disable".into(), "--force".into()]);
                }
                if let Some(path) = path {
                    args.push(path.as_os_str().to_owned());
                }
                run_without_platform(&args)
            };
            let mut source = files(&fixtures().join(fixture));
            source.remove("ConfigDumpInfo.xml");
            let config = String::from_utf8(source["Configuration.xml"].clone())
                .unwrap()
                .replace(
                    "</ChildObjects>",
                    "<CommonModule>CovHandlers</CommonModule></ChildObjects>",
                );
            source.insert("Configuration.xml".into(), config.into_bytes());
            source.insert(module.into(), fs::read(public.join(module)).unwrap());
            let sequence = std::cell::Cell::new(0usize);
            let stage = |source: &std::collections::BTreeMap<String, Vec<u8>>| {
                let number = sequence.get();
                sequence.set(number + 1);
                let folder = dir.join(format!("source-{number}"));
                for (name, bytes) in source {
                    let path = folder.join(name);
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, bytes).unwrap();
                }
                let cf = dir.join(format!("stage-{number}.cf"));
                ok(&run_without_platform(&[
                    "cf".into(),
                    "bootstrap".into(),
                    "--base-free".into(),
                    platform.clone(),
                    folder.into_os_string(),
                    cf.clone().into_os_string(),
                ]));
                eprintln!("{version}/XML={xml_overlay}: definition stage {number}");
                if xml_overlay {
                    let canonical = dir.join(format!("canonical-{number}"));
                    ok(&run_without_platform(&[
                        "cf".into(),
                        "export".into(),
                        platform.clone(),
                        cf.into_os_string(),
                        canonical.clone().into_os_string(),
                    ]));
                    ok(&cli("import", Some(&canonical)));
                } else {
                    ok(&cli("load", Some(&cf)));
                }
            };
            let set_member = |source: &mut std::collections::BTreeMap<String, Vec<u8>>,
                              path: &str,
                              name: &str,
                              xml: Option<&Vec<u8>>| {
                let config = String::from_utf8(source["Configuration.xml"].clone()).unwrap();
                let child = format!("<ScheduledJob>{name}</ScheduledJob>");
                let config = if let Some(bytes) = xml {
                    assert!(source.insert(path.into(), bytes.clone()).is_none());
                    config.replace("</ChildObjects>", &format!("{child}</ChildObjects>"))
                } else {
                    assert!(source.remove(path).is_some());
                    config.replace(&child, "")
                };
                source.insert("Configuration.xml".into(), config.into_bytes());
            };
            let ledger = || {
                let mut db = FileDb::open(&base).unwrap();
                let mut rows = db
                    .config_rows("PARAMS")
                    .unwrap()
                    .into_iter()
                    .filter(|row| row.file_name.eq_ignore_ascii_case(DB_NAMES))
                    .collect::<Vec<_>>();
                rows.sort_by_key(|row| row.part_no);
                DbNames::parse_row(
                    &rows
                        .into_iter()
                        .flat_map(|row| row.binary)
                        .collect::<Vec<_>>(),
                )
                .unwrap()
            };
            let relation = |names: &DbNames, id: uuid::Uuid| {
                let logical = format!(
                    "_{}{}",
                    JobLayout::TABLE_KIND,
                    names
                        .number_of(&id.to_string(), JobLayout::TABLE_KIND)
                        .unwrap()
                );
                let db = FileDb::open(&base).unwrap();
                let matching = db
                    .tables()
                    .filter(|table| table.name.eq_ignore_ascii_case(&logical))
                    .map(|table| table.name.clone())
                    .collect::<Vec<_>>();
                let [actual] = matching.as_slice() else {
                    panic!("{version}: missing/ambiguous physical job {logical}")
                };
                actual.clone()
            };
            let read = |relation: &str| {
                let mut db = FileDb::open(&base).unwrap();
                db.rows(relation).unwrap()
            };
            let write = |relation: &str, rows: &[Row]| {
                let held = open_for_write(&base).unwrap();
                let fingerprint = held.snapshot().unwrap();
                held.mutate_at_snapshot(
                    &fingerprint,
                    &[Mutation::Rows {
                        table: relation,
                        rows,
                    }],
                )
                .unwrap();
            };

            stage(&source);
            ok(&cli("apply", None));
            let empty_names = ledger();
            assert!(
                empty_names
                    .numbers_of(JobLayout::TABLE_KIND)
                    .next()
                    .is_none()
            );
            set_member(
                &mut source,
                predefined,
                "CovPredefined_true",
                Some(&predefined_xml),
            );
            stage(&source);
            ok(&cli("apply", None));
            let first_names = ledger();
            assert_eq!(
                first_names.number_of(&predefined_id.to_string(), JobLayout::TABLE_KIND),
                Some(empty_names.max + 1)
            );
            let first_table = relation(&first_names, predefined_id);
            let first = read(&first_table);
            assert_eq!(first.len(), 1);
            let db = FileDb::open(&base).unwrap();
            let fields = db.table(&first_table).unwrap().fields.clone();
            drop(db);
            let col = |name: &str| {
                fields
                    .iter()
                    .position(|field| field.name.eq_ignore_ascii_case(&format!("_{name}")))
                    .unwrap()
            };
            let mut owned_ordinary = first[0].clone();
            owned_ordinary[col(JobLayout::ID)] = Cell::Binary(vec![0x71; 16]);
            owned_ordinary[col(JobLayout::PREDEFINED)] = Cell::Bool(false);
            owned_ordinary[col("Description")] = Cell::String("Owned ordinary runtime".into());
            write(&first_table, &[first[0].clone(), owned_ordinary.clone()]);

            set_member(&mut source, ordinary, "CovTemplate", Some(&ordinary_xml));
            stage(&source);
            ok(&cli("apply", None));
            let both_names = ledger();
            let second_table = relation(&both_names, ordinary_id);
            assert_ne!(first_table, second_table);
            assert_eq!(
                both_names.number_of(&ordinary_id.to_string(), JobLayout::TABLE_KIND),
                Some(first_names.max + 1)
            );
            assert!(read(&second_table).is_empty());
            assert_eq!(read(&first_table).len(), 2);
            assert!(read(&first_table).contains(&owned_ordinary));
            let mut unrelated = owned_ordinary;
            unrelated[col(JobLayout::METADATA_ID)] =
                Cell::Binary(reference_storage_bytes(ordinary_id.as_bytes()).to_vec());
            unrelated[col(JobLayout::ID)] = Cell::Binary(vec![0x72; 16]);
            unrelated[col("Description")] = Cell::String("Unrelated ordinary runtime".into());
            write(&second_table, std::slice::from_ref(&unrelated));

            set_member(&mut source, predefined, "CovPredefined_true", None);
            stage(&source);
            let mut wrong = unrelated.clone();
            wrong[col(JobLayout::METADATA_ID)] = Cell::Binary(vec![0x73; 16]);
            write(&second_table, &[wrong]);
            let bytes = fs::read(base.join("1Cv8.1CD")).unwrap();
            assert!(!cli("apply", None).status.success());
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), bytes);
            write(&second_table, std::slice::from_ref(&unrelated));
            ok(&cli("apply", None));
            assert!(FileDb::open(&base).unwrap().table(&first_table).is_none());
            assert_eq!(read(&second_table), vec![unrelated.clone()]);
            assert_eq!(ledger(), both_names);

            set_member(
                &mut source,
                predefined,
                "CovPredefined_true",
                Some(&predefined_xml),
            );
            stage(&source);
            ok(&cli("apply", None));
            assert_eq!(
                ledger(),
                both_names,
                "reintroduced owner must keep retired allocation"
            );
            assert_eq!(read(&second_table), vec![unrelated.clone()]);
            let new = read(&first_table);
            assert_eq!(new.len(), 1);
            assert_ne!(new[0][col(JobLayout::ID)], first[0][col(JobLayout::ID)]);
            assert_eq!(new[0][col(JobLayout::PREDEFINED)], Cell::Bool(true));

            set_member(&mut source, ordinary, "CovTemplate", None);
            stage(&source);
            ok(&cli("apply", None));
            assert!(FileDb::open(&base).unwrap().table(&second_table).is_none());
            assert_eq!(read(&first_table), new);
            assert_eq!(ledger(), both_names);
            let final_source = dir.join("final");
            ok(&cli("export", Some(&final_source)));
            assert!(
                final_source.join(predefined).is_file() && !final_source.join(ordinary).exists()
            );
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&cli("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
    assert_eq!(Sha256::digest(fs::read(binary).unwrap()), hash);
}

fn retained_scheduled_job_lifecycle(xml_overlay: bool) {
    use ibcmd_filedb::{Cell, FileDb, Mutation, Row, open_for_write};
    use ibcmd_restructure::scheduled_jobs::JobLayout;
    use sha2::{Digest, Sha256};

    let binary = Path::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    let binary_hash = Sha256::digest(fs::read(binary).unwrap());
    let receipt = run_without_platform(&["build-info".into()]);
    ok(&receipt);
    let compiled: serde_json::Value = serde_json::from_slice(&receipt.stdout).unwrap();
    assert_eq!(compiled["package"], "ibcmd-rs");
    if let Some(expected) = option_env!("IBCMD_BUILD_COMMIT") {
        assert_eq!(compiled["commit"], expected);
    }
    if let Some(expected) = option_env!("IBCMD_BUILD_DIRTY") {
        assert_eq!(compiled["dirty"], expected.parse::<bool>().unwrap());
    }
    eprintln!(
        "ScheduledJob CLI receipt {} sha256={binary_hash:x}",
        String::from_utf8_lossy(&receipt.stdout)
    );
    let descriptor = "ScheduledJobs/CovPredefined_true.xml";
    let module = "CommonModules/CovHandlers.xml";
    for (version, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("retained-scheduled-job");
        let base = dir.join("base");
        let source = dir.join("source");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        let config = String::from_utf8(input["Configuration.xml"].clone()).unwrap().replace("</ChildObjects>","<CommonModule>CovHandlers</CommonModule><ScheduledJob>CovPredefined_true</ScheduledJob></ChildObjects>");
        input.insert("Configuration.xml".into(), config.into_bytes());
        input.insert(module.into(), fs::read(public.join(module)).unwrap());
        input.insert(
            descriptor.into(),
            fs::read(public.join(descriptor)).unwrap(),
        );
        for (relative, bytes) in &input {
            let path = source.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let cli = |operation: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                operation.into(),
                db_path(&base),
                platform.clone(),
            ];
            if operation == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.as_os_str().to_owned());
            }
            run_without_platform(&args)
        };
        // Canonicalize the public descriptor with our own CF writer/reader;
        // the XML import gate checks byte-level readable spelling as well.
        let cf = dir.join("initial.cf");
        let canonical = dir.join("canonical");
        ok(&run_without_platform(&[
            "cf".into(),
            "bootstrap".into(),
            "--base-free".into(),
            platform.clone(),
            source.clone().into_os_string(),
            cf.clone().into_os_string(),
        ]));
        ok(&run_without_platform(&[
            "cf".into(),
            "export".into(),
            platform.clone(),
            cf.into_os_string(),
            canonical.clone().into_os_string(),
        ]));
        eprintln!("{version}: importing canonically exported own ScheduledJob source");
        ok(&cli("import", Some(&canonical)));
        ok(&cli("apply", None));
        let baseline = dir.join("baseline");
        ok(&cli("export", Some(&baseline)));
        let mut db = FileDb::open(&base).unwrap();
        let jobs = db
            .tables()
            .filter(|table| {
                table
                    .name
                    .to_ascii_lowercase()
                    .starts_with(&format!("_{}", JobLayout::TABLE_KIND.to_ascii_lowercase()))
            })
            .map(|table| (table.name.clone(), table.fields.clone()))
            .collect::<Vec<_>>();
        let [(table, fields)] = jobs.as_slice() else {
            panic!("unexpected ScheduledJob table census {version}");
        };
        let column = |name: &str| {
            fields
                .iter()
                .position(|field| field.name.eq_ignore_ascii_case(&format!("_{name}")))
                .unwrap()
        };
        let original = db.rows(table).unwrap();
        drop(db);
        let [predefined] = original.as_slice() else {
            panic!("initial seed {version}");
        };
        let mut custom = predefined.clone();
        custom[column("Description")] = Cell::String("User choice".into());
        custom[column("JobKey")] = Cell::String("user-key".into());
        custom[column("UserName")] = Cell::String("Operator".into());
        custom[column("RestartCount")] = Cell::Number("13".into());
        custom[column("RestartPeriod")] = Cell::Number("61".into());
        let mut ordinary = custom.clone();
        ordinary[column(JobLayout::ID)] = Cell::Binary(vec![0x88; 16]);
        ordinary[column(JobLayout::PREDEFINED)] = Cell::Bool(false);
        ordinary[column("Description")] = Cell::String("Ordinary runtime job".into());
        let write_rows = |rows: &[Row]| {
            let held = open_for_write(&base).unwrap();
            let snapshot = held.snapshot().unwrap();
            held.mutate_at_snapshot(&snapshot, &[Mutation::Rows { table, rows }])
                .unwrap();
        };
        let read_rows = || {
            let mut db = FileDb::open(&base).unwrap();
            let rows = db.rows(table).unwrap();
            assert_eq!(db.verify_table_indexes(table).unwrap(), rows.len());
            rows
        };
        write_rows(&[custom.clone(), ordinary.clone()]);
        let same_rows = |expected: &[Row]| {
            let actual = read_rows();
            assert_eq!(actual.len(), expected.len(), "{version} runtime count");
            assert!(
                expected.iter().all(|row| actual.contains(row)),
                "{version} runtime row changed"
            );
        };
        same_rows(&[custom.clone(), ordinary.clone()]);
        let mut stage = files(&baseline);
        stage.remove("ConfigDumpInfo.xml");
        let before = String::from_utf8(stage[descriptor].clone()).unwrap();
        let changed = before
            .replace(
                "<Description/>",
                "<Description>Metadata description</Description>",
            )
            .replace("<Key/>", "<Key>metadata-key</Key>")
            .replace(
                "<RestartCountOnFailure>3</RestartCountOnFailure>",
                "<RestartCountOnFailure>9</RestartCountOnFailure>",
            )
            .replace(
                "<RestartIntervalOnFailure>10</RestartIntervalOnFailure>",
                "<RestartIntervalOnFailure>50</RestartIntervalOnFailure>",
            );
        assert_ne!(changed, before);
        let sequence = std::cell::Cell::new(0usize);
        let renamed_descriptor = "ScheduledJobs/RenamedJob.xml";
        let write_stage_named = |descriptor_xml: &str, rename: bool| {
            let number = sequence.get();
            sequence.set(number + 1);
            let stage_root = dir.join(format!("stage-{number}"));
            for (relative, bytes) in &stage {
                let path = stage_root.join(if rename && relative == descriptor {
                    renamed_descriptor
                } else {
                    relative
                });
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                if rename && relative == "Configuration.xml" {
                    let updated = String::from_utf8(bytes.clone()).unwrap().replace(
                        "<ScheduledJob>CovPredefined_true</ScheduledJob>",
                        "<ScheduledJob>RenamedJob</ScheduledJob>",
                    );
                    fs::write(path, updated).unwrap();
                } else {
                    fs::write(
                        path,
                        if relative == descriptor {
                            descriptor_xml.as_bytes()
                        } else {
                            bytes
                        },
                    )
                    .unwrap();
                }
            }
            // Exercise the exact retained publication over a complete CF
            // produced by this same own compiler. The raw source overlay's
            // separate XML roundtrip gate is not bypassed or weakened.
            if xml_overlay {
                eprintln!("{version}: import own retained ScheduledJob XML stage {number}");
                ok(&cli("import", Some(&stage_root)));
                return;
            }
            let stage_cf = dir.join(format!("job-stage-{number}.cf"));
            ok(&run_without_platform(&[
                "cf".into(),
                "bootstrap".into(),
                "--base-free".into(),
                platform.clone(),
                stage_root.clone().into_os_string(),
                stage_cf.clone().into_os_string(),
            ]));
            eprintln!("{version}: load own retained ScheduledJob CF stage {number}");
            ok(&cli("load", Some(&stage_cf)));
        };
        let write_stage = |descriptor_xml: &str| write_stage_named(descriptor_xml, false);
        write_stage(&changed);
        // Stale metadata, missing designated instance, and malformed
        // activation all refuse the same stage without changing a byte.
        let mut wrong_owner = custom.clone();
        wrong_owner[column(JobLayout::METADATA_ID)] = Cell::Binary(vec![0x77; 16]);
        let mut malformed = custom.clone();
        malformed[column(JobLayout::ACTIVATION_CONDITION)] = Cell::Binary(vec![1, 2, 3]);
        for rows in [
            vec![wrong_owner, ordinary.clone()],
            vec![ordinary.clone()],
            vec![malformed, ordinary.clone()],
        ] {
            write_rows(&rows);
            let physical = fs::read(base.join("1Cv8.1CD")).unwrap();
            let refusal = cli("apply", None);
            assert!(
                !refusal.status.success(),
                "{version} admitted malformed runtime preimage"
            );
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), physical);
        }
        write_rows(&[custom.clone(), ordinary.clone()]);
        ok(&cli("apply", None));
        same_rows(&[custom.clone(), ordinary.clone()]);
        let off = changed.replace(
            "<Predefined>true</Predefined>",
            "<Predefined>false</Predefined>",
        );
        assert_ne!(off, changed);
        write_stage(&off);
        ok(&cli("apply", None));
        same_rows(std::slice::from_ref(&ordinary));
        let disabled = changed.replace("<Use>true</Use>", "<Use>false</Use>");
        assert_ne!(disabled, changed);
        assert_eq!(ordinary[column("Use")], Cell::Bool(true));
        for (stage, enabled) in [(&changed, true), (&disabled, false)] {
            write_stage(stage);
            ok(&cli("apply", None));
            let actual = read_rows();
            assert_eq!(actual.len(), 2);
            assert!(actual.contains(&ordinary));
            let seeded = actual
                .iter()
                .find(|row| row[column(JobLayout::PREDEFINED)] == Cell::Bool(true))
                .unwrap();
            assert_ne!(seeded[column(JobLayout::ID)], custom[column(JobLayout::ID)]);
            assert_eq!(
                seeded[column("Description")],
                Cell::String("Metadata description".into())
            );
            assert_eq!(
                seeded[column("JobKey")],
                Cell::String("metadata-key".into())
            );
            assert_eq!(seeded[column("RestartCount")], Cell::Number("9".into()));
            assert_eq!(seeded[column("RestartPeriod")], Cell::Number("50".into()));
            assert_eq!(seeded[column("Use")], Cell::Bool(enabled));
            if enabled {
                write_stage(&off);
                ok(&cli("apply", None));
                same_rows(std::slice::from_ref(&ordinary));
                let ordinary_disabled = off.replace("<Use>true</Use>", "<Use>false</Use>");
                write_stage(&ordinary_disabled);
                ok(&cli("apply", None));
                same_rows(std::slice::from_ref(&ordinary));
                write_stage(&off);
                ok(&cli("apply", None));
                same_rows(std::slice::from_ref(&ordinary));
            }
        }
        let retained_rows = read_rows();
        write_stage(&changed);
        ok(&cli("apply", None));
        same_rows(&retained_rows);
        let renamed = disabled
            .replace("<Name>CovPredefined_true</Name>", "<Name>RenamedJob</Name>")
            .replace(
                "CommonModule.CovHandlers.CovJob",
                "CommonModule.CovHandlers.ChangedHandler",
            );
        assert_ne!(renamed, disabled);
        write_stage_named(&renamed, true);
        ok(&cli("apply", None));
        same_rows(&retained_rows);
        let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
        ok(&cli("apply", None));
        assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        let exported = dir.join("final");
        ok(&cli("export", Some(&exported)));
        assert!(!exported.join(descriptor).exists());
        let final_xml = fs::read_to_string(exported.join(renamed_descriptor)).unwrap();
        assert!(
            final_xml.contains("<Description>Metadata description</Description>")
                && final_xml.contains("<Predefined>true</Predefined>")
                && final_xml.contains("<Use>false</Use>")
                && final_xml.contains("<Name>RenamedJob</Name>")
                && final_xml
                    .contains("<MethodName>CommonModule.CovHandlers.ChangedHandler</MethodName>")
        );
    }
    assert_eq!(Sha256::digest(fs::read(binary).unwrap()), binary_hash);
}

#[test]
fn existing_file_owned_unreferenced_task_form_preserves_reserved_uuids() {
    existing_file_owned_task_form(false);
}

#[test]
fn existing_file_owned_task_form_standard_roles_preserve_reserved_uuids() {
    existing_file_owned_task_form(true);
}

fn form_role_source(
    source: &BTreeMap<String, Vec<u8>>,
    owner_path: &str,
    qualified_form: &str,
    property: &str,
) -> BTreeMap<String, Vec<u8>> {
    let mut result = source.clone();
    let mut xml = String::from_utf8(source[owner_path].clone()).unwrap();
    for (name, _) in ibcmd_restructure::service_cache::OWNED_FORM_REFERENCES {
        xml = xml.replace(
            &format!("<{name}>{qualified_form}</{name}>"),
            &format!("<{name}/>"),
        );
    }
    let empty = format!("<{property}/>");
    assert!(xml.contains(&empty));
    xml = xml.replace(
        &empty,
        &format!("<{property}>{qualified_form}</{property}>"),
    );
    result.insert(owner_path.into(), xml.into_bytes());
    result
}

fn assert_standard_owned_form_help(
    before: &[u8],
    current: &[u8],
    source: &BTreeMap<String, Vec<u8>>,
    owner_path: &str,
    id: &str,
    qualified_form: &str,
) {
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    let xml = std::str::from_utf8(&source[owner_path]).unwrap();
    let role = ibcmd_restructure::service_cache::OWNED_FORM_REFERENCES
        .iter()
        .find_map(|(property, role)| {
            xml.contains(&format!("<{property}>{qualified_form}</{property}>"))
                .then_some(*role)
        });
    let Some(role) = role else {
        assert_eq!(current, before);
        return;
    };
    let mut actual = HelpProps::parse(current).unwrap();
    let expected_form = HelpProps::owned_form_entry(id, role);
    assert_eq!(
        actual
            .entries
            .iter()
            .filter(|item| item.key == id)
            .collect::<Vec<_>>(),
        vec![&expected_form]
    );
    actual.entries.retain(|item| item.key != id);
    let mut prior = HelpProps::parse(before).unwrap();
    actual.entries.sort_by(|a, b| a.key.cmp(&b.key));
    prior.entries.sort_by(|a, b| a.key.cmp(&b.key));
    assert_eq!(actual, prior);
}

fn existing_file_owned_task_form(with_roles: bool) {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_metadata_model::metadata_model::objects::task_reserved_uuids;
    use ibcmd_restructure::{
        brace::{Brace, parse_row_strict, serialize_row},
        configuration_service::inflate_complete_row,
        service_cache::{
            DB_NAMES,
            rows::{HELP_PROPS, REGISTRY, SYNONYMS},
        },
    };
    use ibcmd_schema::business_task::TASK_RESERVED_UUID_SLOTS;
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|def| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&def.name.as_str()))
            .map(|def| (def.name.clone(), db.rows(&def.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    let service = |base: &Path, table: &str, name: &str| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows(table)
            .unwrap()
            .into_iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        assert!(!rows.is_empty(), "missing {table}/{name}");
        rows.sort_by_key(|row| row.part_no);
        rows.into_iter()
            .flat_map(|row| row.binary)
            .collect::<Vec<_>>()
    };
    let write = |root: &Path, source: &BTreeMap<String, Vec<u8>>| {
        for (name, bytes) in source {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    };
    const OWNER: &str = "Tasks/CovTask.xml";
    const FORM: &str = "Tasks/CovTask/Forms/OwnTaskForm.xml";
    const BODY: &str = "Tasks/CovTask/Forms/OwnTaskForm/Ext/Form.xml";
    const FORM_ID: &str = "817af300-0000-4000-8000-000000000001";
    const QUALIFIED_FORM: &str = "Task.CovTask.Form.OwnTaskForm";
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (profile, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-owned-task-form");
        let base = dir.join("base");
        let public = repo
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        let mut initial = files(&fixtures().join(fixture));
        initial.remove("ConfigDumpInfo.xml");
        initial.insert("Configuration.xml".into(), String::from_utf8(initial["Configuration.xml"].clone()).unwrap().replace("\t\t</ChildObjects>","\t\t\t<BusinessProcess>CovTemplate</BusinessProcess>\r\n\t\t\t<Task>CovTask</Task>\r\n\t\t</ChildObjects>").into_bytes());
        for path in ["BusinessProcesses/CovTemplate.xml", OWNER] {
            initial.insert(path.into(), fs::read(public.join(path)).unwrap());
        }
        let owner = ibcmd_metadata_blob::parse_simple_metadata_xml_properties(&initial[OWNER])
            .unwrap()
            .uuid;
        let platform: std::ffi::OsString = format!("--platform={profile}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.as_os_str().to_owned());
            }
            run_without_platform(&args)
        };
        let start = dir.join("start");
        write(&start, &initial);
        ok(&run("import", Some(&start)));
        ok(&run("apply", None));
        // The retained native Task descriptor has two schema-owned dormant
        // UUID positions not expressible in XML. This generated image
        // exercises the same concrete layout without using a native tool.
        let mut db = FileDb::open(&base).unwrap();
        let mut rows = db.config_rows("CONFIG").unwrap();
        drop(db);
        let matching = rows
            .iter_mut()
            .filter(|row| row.file_name.eq_ignore_ascii_case(&owner))
            .collect::<Vec<_>>();
        let [row] = matching.as_slice() else {
            panic!("expected one compact Task descriptor part")
        };
        let mut tree = parse_row_strict(&inflate_complete_row(&row.binary).unwrap()).unwrap();
        let [_, record, ..] = tree.as_list_mut().unwrap().as_mut_slice() else {
            panic!("Task envelope")
        };
        let record = record.as_list_mut().unwrap();
        let retained = [
            uuid::Uuid::from_u128(0x817af300_0000_4000_8000_000000000002),
            uuid::Uuid::from_u128(0x817af300_0000_4000_8000_000000000003),
        ];
        for (slot, id) in TASK_RESERVED_UUID_SLOTS.into_iter().zip(retained) {
            record[slot] = Brace::atom(id.to_string());
        }
        assert_eq!(task_reserved_uuids(&tree).unwrap(), retained);
        let packed = ibcmd_module_blob::deflate_raw(&serialize_row(&tree)).unwrap();
        let target = rows
            .iter_mut()
            .find(|row| row.file_name.eq_ignore_ascii_case(&owner))
            .unwrap();
        target.data_size = packed.len() as u64;
        target.binary = packed;
        ibcmd_filedb::replace_config_table(&base, "CONFIG", &rows).unwrap();
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        let mut plain = files(&baseline);
        plain.remove("ConfigDumpInfo.xml");
        let physical_before = physical(&base);
        let caches = |base: &Path| {
            [DB_NAMES, REGISTRY, HELP_PROPS, SYNONYMS]
                .map(|name| inflate_complete_row(&service(base, "PARAMS", name)).unwrap())
        };
        let before = caches(&base);
        let mut added = plain.clone();
        added.insert(
            OWNER.into(),
            String::from_utf8(plain[OWNER].clone())
                .unwrap()
                .replace(
                    "<ChildObjects/>",
                    "<ChildObjects>\r\n\t\t\t<Form>OwnTaskForm</Form>\r\n\t\t</ChildObjects>",
                )
                .into_bytes(),
        );
        let donor = fs::read_to_string(
            public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml"),
        )
        .unwrap()
        .replace("0bea80ba-0214-5714-8e41-451e8bbd69ea", FORM_ID)
        .replace("CovOwnedScalarButtonCheck_true", "OwnTaskForm");
        added.insert(FORM.into(), donor.into_bytes());
        added.insert(
            BODY.into(),
            fs::read(public.join("CommonForms/CovBoundButtonCheck_true/Ext/Form.xml")).unwrap(),
        );
        if with_roles {
            added = form_role_source(&added, OWNER, QUALIFIED_FORM, "DefaultObjectForm");
        }
        let mut edited = added.clone();
        edited.insert(
            BODY.into(),
            String::from_utf8(added[BODY].clone())
                .unwrap()
                .replace("\t\t\t<Check>true</Check>\r\n", "")
                .into_bytes(),
        );
        let mut flags = edited.clone();
        flags.insert(
            FORM.into(),
            String::from_utf8(added[FORM].clone())
                .unwrap()
                .replace(
                    "<IncludeHelpInContents>false",
                    "<IncludeHelpInContents>true",
                )
                .replace(
                    "<v8:content>DeepForm</v8:content>",
                    "<v8:content>Changed task form</v8:content>",
                )
                .into_bytes(),
        );
        let mut bodyless = added.clone();
        assert!(bodyless.remove(BODY).is_some());
        let role_states = if with_roles {
            [
                "DefaultChoiceForm",
                "AuxiliaryChoiceForm",
                "DefaultListForm",
                "AuxiliaryListForm",
                "AuxiliaryObjectForm",
                "DefaultObjectForm",
            ]
            .iter()
            .map(|property| form_role_source(&added, OWNER, QUALIFIED_FORM, property))
            .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut states = vec![&added, &edited, &flags, &added, &bodyless, &added];
        states.extend(role_states.iter());
        states.push(&plain);
        for (index, expected) in states.into_iter().enumerate() {
            let source = dir.join(format!("edit-{index}"));
            write(&source, expected);
            ok(&run("import", Some(&source)));
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{profile}/{index}: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            let actual_owner =
                parse_row_strict(&inflate_complete_row(&service(&base, "CONFIG", &owner)).unwrap())
                    .unwrap();
            assert_eq!(
                task_reserved_uuids(&actual_owner).unwrap(),
                retained,
                "{profile}/{index} hidden Task identities"
            );
            assert_eq!(physical(&base), physical_before);
            let current = caches(&base);
            assert_eq!(current[0], before[0]);
            if with_roles {
                assert_standard_owned_form_help(
                    &before[2],
                    &current[2],
                    expected,
                    OWNER,
                    FORM_ID,
                    QUALIFIED_FORM,
                );
            } else {
                assert_eq!(current[2], before[2]);
            }
            assert_eq!(current[3], before[3]);
            assert_eq!(current[1] == before[1], !expected.contains_key(FORM));
            assert!(
                FileDb::open(&base)
                    .unwrap()
                    .config_rows("CONFIGSAVE")
                    .unwrap()
                    .is_empty()
            );
            let output = dir.join(format!("out-{index}"));
            ok(&run("export", Some(&output)));
            let mut actual = files(&output);
            actual.remove("ConfigDumpInfo.xml");
            let delta = expected
                .keys()
                .chain(actual.keys())
                .filter(|key| expected.get(*key) != actual.get(*key))
                .collect::<BTreeSet<_>>();
            assert!(delta.is_empty(), "{profile}/{index} {delta:?}");
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn existing_file_owned_unreferenced_journal_managed_forms_on_both_exact_profiles() {
    existing_file_owned_unreferenced_parent_forms(true, false);
}

#[test]
fn existing_file_owned_unreferenced_businessprocess_managed_forms_on_both_exact_profiles() {
    existing_file_owned_unreferenced_parent_forms(false, false);
}

#[test]
fn existing_file_owned_businessprocess_managed_forms_standard_roles_on_both_exact_profiles() {
    existing_file_owned_unreferenced_parent_forms(false, true);
}

#[test]
fn existing_file_owned_reference_layout_managed_forms_on_both_exact_profiles() {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        service_cache::{
            DB_NAMES,
            OwnedFormRole::{Choice, List, Object},
            rows::{HELP_PROPS, REGISTRY, SYNONYMS},
        },
    };
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    let families = [
        ("Enums", "Enum", "CovTemplate", "DefaultListForm", List),
        (
            "ExchangePlans",
            "ExchangePlan",
            "CovTemplate",
            "DefaultObjectForm",
            Object,
        ),
        (
            "ChartsOfCharacteristicTypes",
            "ChartOfCharacteristicTypes",
            "CovTemplate",
            "DefaultObjectForm",
            Object,
        ),
        (
            "ChartsOfAccounts",
            "ChartOfAccounts",
            "CovTemplate",
            "DefaultObjectForm",
            Object,
        ),
        (
            "ChartsOfCalculationTypes",
            "ChartOfCalculationTypes",
            "CovCalculationTypes",
            "DefaultObjectForm",
            Object,
        ),
    ];
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|t| TableDefinition {
                name: t.name.clone(),
                fields: t.fields.clone(),
                indexes: t.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|d| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&d.name.as_str()))
            .map(|d| (d.name.clone(), db.rows(&d.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    let cache = |base: &Path, name: &str| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        assert!(!rows.is_empty());
        rows.sort_by_key(|row| row.part_no);
        rows.into_iter()
            .flat_map(|row| row.binary)
            .collect::<Vec<_>>()
    };
    let write = |root: &Path, tree: &BTreeMap<String, Vec<u8>>| {
        for (name, bytes) in tree {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    };
    for (profile, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-wide-owned-managed-forms");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        let mut plain = files(&fixtures().join(fixture));
        plain.remove("ConfigDumpInfo.xml");
        let declarations = families
            .iter()
            .map(|(_, kind, owner, _, _)| format!("<{kind}>{owner}</{kind}>"))
            .collect::<String>();
        let root = String::from_utf8(plain["Configuration.xml"].clone())
            .unwrap()
            .replace("</ChildObjects>", &(declarations + "</ChildObjects>"));
        plain.insert("Configuration.xml".into(), root.into_bytes());
        for (folder, _, owner, _, _) in families {
            let path = format!("{folder}/{owner}.xml");
            plain.insert(path.clone(), fs::read(public.join(path)).unwrap());
        }
        let base = dir.join("base");
        let platform: std::ffi::OsString = format!("--platform={profile}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.as_os_str().to_owned());
            }
            run_without_platform(&args)
        };
        let start = dir.join("start");
        write(&start, &plain);
        ok(&run("import", Some(&start)));
        ok(&run("apply", None));
        let before = dir.join("before");
        ok(&run("export", Some(&before)));
        plain = files(&before);
        plain.remove("ConfigDumpInfo.xml");
        let before_physical = physical(&base);
        let before_names = cache(&base, DB_NAMES);
        let services = |base: &Path| {
            [REGISTRY, HELP_PROPS, SYNONYMS]
                .map(|name| inflate_complete_row(&cache(base, name)).unwrap())
        };
        let before_services = services(&base);
        let donor = fs::read_to_string(
            public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml"),
        )
        .unwrap();
        let donor_body =
            fs::read(public.join("CommonForms/CovBoundButtonCheck_true/Ext/Form.xml")).unwrap();
        let mut added = plain.clone();
        let mut reference_only = plain.clone();
        let form = "OwnedWideForm";
        let mut identities = Vec::new();
        for (i, (folder, kind, owner, default, primary_role)) in families.into_iter().enumerate() {
            let id = uuid::Uuid::from_u128(0x817af700_0000_4000_8000_000000000000 + i as u128)
                .to_string();
            identities.push((id.clone(), primary_role));
            let owner_path = format!("{folder}/{owner}.xml");
            let descriptor = format!("{folder}/{owner}/Forms/{form}.xml");
            let body = format!("{folder}/{owner}/Forms/{form}/Ext/Form.xml");
            let owner_xml = String::from_utf8(plain[&owner_path].clone()).unwrap();
            assert!(
                owner_xml.contains("<ChildObjects/>")
                    && owner_xml.contains(&format!("<{default}/>"))
            );
            let xml = owner_xml.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>\r\n\t\t\t<Form>{form}</Form>\r\n\t\t</ChildObjects>"),
            );
            let reference = format!("{kind}.{owner}.Form.{form}");
            added.insert(
                owner_path.clone(),
                xml.replace(
                    &format!("<{default}/>"),
                    &format!("<{default}>{reference}</{default}>"),
                )
                .into_bytes(),
            );
            reference_only.insert(
                owner_path,
                xml.replace(
                    "<AuxiliaryChoiceForm/>",
                    &format!("<AuxiliaryChoiceForm>{reference}</AuxiliaryChoiceForm>"),
                )
                .into_bytes(),
            );
            let xml = donor
                .replace("0bea80ba-0214-5714-8e41-451e8bbd69ea", &id)
                .replace("CovOwnedScalarButtonCheck_true", form);
            for tree in [&mut added, &mut reference_only] {
                tree.insert(descriptor.clone(), xml.as_bytes().to_vec());
                tree.insert(body.clone(), donor_body.clone());
            }
        }
        let mut body_only = added.clone();
        let mut edited = reference_only.clone();
        let mut bodyless = added.clone();
        for (folder, _, owner, _, _) in families {
            let descriptor = format!("{folder}/{owner}/Forms/{form}.xml");
            let body = format!("{folder}/{owner}/Forms/{form}/Ext/Form.xml");
            let changed = String::from_utf8(donor_body.clone())
                .unwrap()
                .replace("\t\t\t<Check>true</Check>\r\n", "");
            assert_ne!(changed.as_bytes(), donor_body);
            for tree in [&mut body_only, &mut edited] {
                tree.insert(body.clone(), changed.as_bytes().to_vec());
            }
            let xml = String::from_utf8(added[&descriptor].clone())
                .unwrap()
                .replace(
                    "<IncludeHelpInContents>false",
                    "<IncludeHelpInContents>true",
                );
            assert_ne!(xml.as_bytes(), added[&descriptor]);
            edited.insert(descriptor, xml.into_bytes());
            bodyless.remove(&body).unwrap();
        }
        let mut added_services = None;
        for (i, (expected, member, body, alternate, registry_changed)) in [
            (&added, true, true, false, false),
            (&body_only, true, true, false, false),
            (&added, true, true, false, false),
            (&reference_only, true, true, true, false),
            (&edited, true, true, true, true),
            (&added, true, true, false, false),
            (&bodyless, true, false, false, false),
            (&added, true, true, false, false),
            (&plain, false, false, false, false),
        ]
        .into_iter()
        .enumerate()
        {
            let source = dir.join(format!("edit-{i}"));
            write(&source, expected);
            let imported = run("import", Some(&source));
            assert!(
                imported.status.success(),
                "{profile}/{i} import: {}",
                String::from_utf8_lossy(&imported.stderr)
            );
            let stage = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), stage);
                panic!(
                    "{profile}/{i} apply: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            let out = dir.join(format!("out-{i}"));
            ok(&run("export", Some(&out)));
            let mut actual = files(&out);
            actual.remove("ConfigDumpInfo.xml");
            let delta = expected
                .keys()
                .chain(actual.keys())
                .filter(|key| expected.get(*key) != actual.get(*key))
                .collect::<BTreeSet<_>>();
            assert!(delta.is_empty(), "{profile}/{i}: {delta:?}");
            assert_eq!(physical(&base), before_physical);
            assert_eq!(cache(&base, DB_NAMES), before_names);
            let mut db = FileDb::open(&base).unwrap();
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            let rows = db.config_rows("CONFIG").unwrap();
            let current = services(&base);
            let help = HelpProps::parse(&current[1]).unwrap();
            for (id, primary) in &identities {
                assert_eq!(
                    rows.iter().any(|r| r.file_name.eq_ignore_ascii_case(id)),
                    member
                );
                assert_eq!(
                    rows.iter()
                        .any(|r| r.file_name.eq_ignore_ascii_case(&format!("{id}.0"))),
                    body
                );
                let expected = member.then(|| {
                    HelpProps::owned_form_entry(id, if alternate { Choice } else { *primary })
                });
                assert_eq!(
                    help.entries.iter().find(|entry| entry.key == *id),
                    expected.as_ref()
                );
            }
            if !member {
                assert_eq!(current, before_services);
            } else if let Some(first) = &added_services {
                let first: &[Vec<u8>; 3] = first;
                assert_eq!(current[0] == first[0], !registry_changed);
                assert_eq!(current[1] == first[1], !alternate);
                assert_eq!(current[2], first[2]);
            } else {
                added_services = Some(current);
            }
            drop(db);
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn existing_file_owned_settings_storage_managed_forms_on_both_exact_profiles() {
    use ibcmd_restructure::service_cache::OwnedFormRole::{SettingsLoad, SettingsSave};
    existing_file_specialty_form_owners(
        &[("SettingsStorages", "SettingsStorage", "CovTemplate")],
        &[],
        &[
            ("DefaultLoadForm", SettingsLoad),
            ("DefaultSaveForm", SettingsSave),
        ],
    );
}

#[test]
fn existing_file_owned_form_roles_preserve_exact_retained_help_on_both_profiles() {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::{
        brace::Brace,
        configuration_service::{inflate_complete_row, parse_versions_plain},
        service_cache::{
            HELP_PAGE_UUID, HELP_REFERENCE_PROPERTY, OwnedFormRole, SI_VERSIONS, rows::HELP_PROPS,
        },
    };
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    const ID: &str = "817af981-0000-4000-8000-000000000001";
    const OWNER: &str = "SettingsStorages/CovTemplate.xml";
    const FORM: &str = "SettingsStorages/CovTemplate/Forms/OwnHelpForm.xml";
    const PREFIX: &str = "SettingsStorages/CovTemplate/Forms/OwnHelpForm/";
    const QUALIFIED: &str = "SettingsStorage.CovTemplate.Form.OwnHelpForm";
    let help_name = format!("{ID}.1");
    let page = ibcmd_metadata_blob::pack_help_blob_from_parts(
        &[(
            "ru".into(),
            b"<html><body>Retained generated Form help</body></html>".to_vec(),
        )],
        &[],
    )
    .unwrap()
    .blob;
    let pointer = (
        HELP_REFERENCE_PROPERTY.to_owned(),
        Brace::list(vec![
            Brace::str("S"),
            Brace::str(format!(
                "v8config://v8cfgHelp/mdobject/id{ID}/{HELP_PAGE_UUID}"
            )),
        ]),
    );
    let write = |root: &Path, tree: &BTreeMap<String, Vec<u8>>| {
        for (name, bytes) in tree {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    };
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|t| TableDefinition {
                name: t.name.clone(),
                fields: t.fields.clone(),
                indexes: t.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|d| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&d.name.as_str()))
            .map(|d| (d.name.clone(), db.rows(&d.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    for (profile, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("retained-owned-form-help");
        let base = dir.join("base");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        let mut src = files(&fixtures().join(fixture));
        src.remove("ConfigDumpInfo.xml");
        src.insert(
            "Configuration.xml".into(),
            String::from_utf8(src["Configuration.xml"].clone())
                .unwrap()
                .replace(
                    "</ChildObjects>",
                    "<SettingsStorage>CovTemplate</SettingsStorage></ChildObjects>",
                )
                .into_bytes(),
        );
        src.insert(
            OWNER.into(),
            fs::read_to_string(public.join(OWNER))
                .unwrap()
                .replace(
                    "<ChildObjects/>",
                    "<ChildObjects><Form>OwnHelpForm</Form></ChildObjects>",
                )
                .replace(
                    "<DefaultLoadForm/>",
                    &format!("<DefaultLoadForm>{QUALIFIED}</DefaultLoadForm>"),
                )
                .into_bytes(),
        );
        src.insert(
            FORM.into(),
            fs::read_to_string(
                public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml"),
            )
            .unwrap()
            .replace("0bea80ba-0214-5714-8e41-451e8bbd69ea", ID)
            .replace("CovOwnedScalarButtonCheck_true", "OwnHelpForm")
            .into_bytes(),
        );
        src.insert(
            format!("{PREFIX}Ext/Form.xml"),
            fs::read(public.join("CommonForms/CovBoundButtonCheck_true/Ext/Form.xml")).unwrap(),
        );
        let platform: std::ffi::OsString = format!("--platform={profile}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.as_os_str().to_owned());
            }
            run_without_platform(&args)
        };
        let start = dir.join("start");
        write(&start, &src);
        ok(&run("import", Some(&start)));
        ok(&run("apply", None));
        // Generated historical-shaped preimage; the limited contract is
        // retaining, not creating, the Help asset on an existing Form.
        let mut db = FileDb::open(&base).unwrap();
        let mut config = db.config_rows("CONFIG").unwrap();
        let mut params = db.config_rows("PARAMS").unwrap();
        drop(db);
        assert!(!config.iter().any(|row| row.file_name == help_name));
        let mut retained = config
            .iter()
            .find(|row| row.file_name == format!("{ID}.0"))
            .unwrap()
            .clone();
        retained.file_name = help_name.clone();
        retained.part_no = 0;
        retained.binary = page.clone();
        retained.data_size = page.len() as u64;
        let version = config
            .iter_mut()
            .find(|row| row.file_name.eq_ignore_ascii_case("versions"))
            .unwrap();
        assert_eq!(version.part_no, 0);
        version.binary = ibcmd_module_blob::patch_versions_blob_bytes_allowing_additions(
            &version.binary,
            &[help_name.clone()],
            true,
        )
        .unwrap()
        .blob;
        version.data_size = version.binary.len() as u64;
        let help_version = parse_versions_plain(&inflate_complete_row(&version.binary).unwrap())
            .unwrap()
            .entries[&help_name]
            .clone();
        config.push(retained.clone());
        let cache = params
            .iter_mut()
            .find(|row| row.file_name.eq_ignore_ascii_case(HELP_PROPS))
            .unwrap();
        assert_eq!(cache.part_no, 0);
        let mut values = HelpProps::parse(&inflate_complete_row(&cache.binary).unwrap()).unwrap();
        values
            .entries
            .iter_mut()
            .find(|entry| entry.key == ID)
            .unwrap()
            .props
            .insert(0, pointer.clone());
        cache.binary = ibcmd_module_blob::deflate_raw(&values.render()).unwrap();
        cache.data_size = cache.binary.len() as u64;
        let si = params
            .iter_mut()
            .find(|row| row.file_name.eq_ignore_ascii_case(SI_VERSIONS))
            .unwrap();
        assert_eq!(si.part_no, 0);
        si.binary = ibcmd_restructure_engine::si::set_si_version(
            &si.binary,
            HELP_PROPS,
            uuid::Uuid::new_v4(),
        )
        .unwrap();
        si.data_size = si.binary.len() as u64;
        ibcmd_filedb::replace_config_table(&base, "CONFIG", &config).unwrap();
        ibcmd_filedb::replace_config_table(&base, "PARAMS", &params).unwrap();
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        let mut initial = files(&baseline);
        initial.remove("ConfigDumpInfo.xml");
        assert!(initial.contains_key(&format!("{PREFIX}Ext/Help.xml")));
        let before_physical = physical(&base);
        let role_source = |source: &BTreeMap<String, Vec<u8>>, role: Option<&str>| {
            let mut tree = source.clone();
            let mut xml = String::from_utf8(tree[OWNER].clone()).unwrap();
            for prop in ["DefaultLoadForm", "DefaultSaveForm"] {
                xml = xml.replace(
                    &format!("<{prop}>{QUALIFIED}</{prop}>"),
                    &format!("<{prop}/>"),
                );
            }
            if let Some(prop) = role {
                xml = xml.replace(
                    &format!("<{prop}/>"),
                    &format!("<{prop}>{QUALIFIED}</{prop}>"),
                );
            }
            tree.insert(OWNER.into(), xml.into_bytes());
            tree
        };
        let save = role_source(&initial, Some("DefaultSaveForm"));
        let mut descriptor = save.clone();
        descriptor.insert(
            FORM.into(),
            String::from_utf8(save[FORM].clone())
                .unwrap()
                .replace(
                    "<IncludeHelpInContents>false",
                    "<IncludeHelpInContents>true",
                )
                .into_bytes(),
        );
        assert_ne!(descriptor[FORM], save[FORM]);
        let unassigned = role_source(&initial, None);
        let states = [
            (&save, Some(OwnedFormRole::SettingsSave)),
            (&descriptor, Some(OwnedFormRole::SettingsSave)),
            (&unassigned, None),
            (&initial, Some(OwnedFormRole::SettingsLoad)),
        ];
        for (index, (expected, role)) in states.into_iter().enumerate() {
            let src = dir.join(format!("edit-{index}"));
            write(&src, expected);
            let imported = run("import", Some(&src));
            assert!(
                imported.status.success(),
                "{profile}/{index} import {}",
                String::from_utf8_lossy(&imported.stderr)
            );
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{profile}/{index} apply: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            let mut db = FileDb::open(&base).unwrap();
            let config = db.config_rows("CONFIG").unwrap();
            let params = db.config_rows("PARAMS").unwrap();
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            drop(db);
            let help_rows = config
                .iter()
                .filter(|row| row.file_name == help_name)
                .collect::<Vec<_>>();
            let [actual_help] = help_rows.as_slice() else {
                panic!("retained Form Help part census")
            };
            assert_eq!(
                (
                    &actual_help.file_name,
                    actual_help.part_no,
                    actual_help.data_size,
                    actual_help.attributes,
                    &actual_help.binary
                ),
                (
                    &retained.file_name,
                    retained.part_no,
                    retained.data_size,
                    retained.attributes,
                    &retained.binary
                )
            );
            // Creation/Modified follow the ordinary full-stage publication
            // clock, not the Help payload/version identity contract.
            eprintln!(
                "{profile}/{index} Help row clock changed={}",
                actual_help.creation != retained.creation
                    || actual_help.modified != retained.modified
            );
            let version = config
                .iter()
                .find(|row| row.file_name.eq_ignore_ascii_case("versions"))
                .unwrap();
            assert_eq!(
                parse_versions_plain(&inflate_complete_row(&version.binary).unwrap())
                    .unwrap()
                    .entries[&help_name],
                help_version
            );
            let help = params
                .iter()
                .find(|row| row.file_name.eq_ignore_ascii_case(HELP_PROPS))
                .unwrap();
            let mut actual =
                HelpProps::parse(&inflate_complete_row(&help.binary).unwrap()).unwrap();
            let mut wanted = vec![pointer.clone()];
            if let Some(role) = role {
                wanted.extend(HelpProps::owned_form_entry(ID, role).props);
            }
            assert_eq!(
                actual
                    .entries
                    .iter()
                    .find(|entry| entry.key == ID)
                    .unwrap()
                    .props,
                wanted
            );
            let mut prior = values.clone();
            actual.entries.retain(|entry| entry.key != ID);
            prior.entries.retain(|entry| entry.key != ID);
            actual.entries.sort_by(|a, b| a.key.cmp(&b.key));
            prior.entries.sort_by(|a, b| a.key.cmp(&b.key));
            assert_eq!(actual, prior);
            assert_eq!(physical(&base), before_physical);
            let out = dir.join(format!("out-{index}"));
            ok(&run("export", Some(&out)));
            let mut actual = files(&out);
            actual.remove("ConfigDumpInfo.xml");
            assert_eq!(actual, *expected);
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn existing_file_owned_filter_criterion_managed_forms_on_both_exact_profiles() {
    existing_file_specialty_form_owners(
        &[("FilterCriteria", "FilterCriterion", "CovTemplate")],
        &[("Documents", "Document", "CovRecorder")],
        &[(
            "DefaultForm",
            ibcmd_restructure::service_cache::OwnedFormRole::List,
        )],
    );
}

#[test]
fn existing_file_owned_information_register_managed_forms_on_both_exact_profiles() {
    use ibcmd_restructure::service_cache::OwnedFormRole::{List, RegisterRecord};
    existing_file_specialty_form_owners(
        &[("InformationRegisters", "InformationRegister", "CovTemplate")],
        &[],
        &[
            ("DefaultRecordForm", RegisterRecord),
            ("DefaultListForm", List),
        ],
    );
}

#[test]
fn existing_file_owned_journal_managed_forms_measured_default_role() {
    existing_file_specialty_form_owners(
        &[("DocumentJournals", "DocumentJournal", "CovTemplate")],
        &[("Documents", "Document", "CovRecorder")],
        &[(
            "DefaultForm",
            ibcmd_restructure::service_cache::OwnedFormRole::List,
        )],
    );
}

#[test]
fn existing_file_owned_accumulation_register_managed_forms_on_both_exact_profiles() {
    existing_file_specialty_form_owners(
        &[
            (
                "AccumulationRegisters",
                "AccumulationRegister",
                "CovTemplate_Acc",
            ),
            (
                "AccumulationRegisters",
                "AccumulationRegister",
                "CovRegisterType_Turnovers_Acc",
            ),
        ],
        &[
            ("Documents", "Document", "CovAccumulationRecorder"),
            (
                "AccumulationRegisters",
                "AccumulationRegister",
                "CovUseStandardCommands_false_Acc",
            ),
            (
                "AccumulationRegisters",
                "AccumulationRegister",
                "CovIncludeHelpInContents_true_Acc",
            ),
            (
                "AccumulationRegisters",
                "AccumulationRegister",
                "CovEnableTotalsSplitting_true_Acc",
            ),
        ],
        &[(
            "DefaultListForm",
            ibcmd_restructure::service_cache::OwnedFormRole::List,
        )],
    );
}

#[test]
fn existing_file_owned_accounting_register_managed_forms_on_both_exact_profiles() {
    existing_file_specialty_form_owners(
        &[
            (
                "AccountingRegisters",
                "AccountingRegister",
                "CovTemplate_Bk",
            ),
            (
                "AccountingRegisters",
                "AccountingRegister",
                "CovCorrespondence_true_Bk",
            ),
        ],
        &[
            ("ChartsOfAccounts", "ChartOfAccounts", "CovAccounts"),
            ("Documents", "Document", "CovAccountingRecorder"),
            (
                "AccountingRegisters",
                "AccountingRegister",
                "CovDataLockControlMode_Automatic_Bk",
            ),
            (
                "AccountingRegisters",
                "AccountingRegister",
                "CovEnableTotalsSplitting_true_Bk",
            ),
            (
                "AccountingRegisters",
                "AccountingRegister",
                "CovIncludeHelpInContents_true_Bk",
            ),
            (
                "AccountingRegisters",
                "AccountingRegister",
                "CovUseStandardCommands_false_Bk",
            ),
        ],
        &[(
            "DefaultListForm",
            ibcmd_restructure::service_cache::OwnedFormRole::List,
        )],
    );
}

#[test]
fn existing_file_owned_calculation_register_managed_forms_on_both_exact_profiles() {
    existing_file_specialty_form_owners(
        &[
            (
                "CalculationRegisters",
                "CalculationRegister",
                "CovTemplate_Calc",
            ),
            (
                "CalculationRegisters",
                "CalculationRegister",
                "CovBasePeriod_true_Calc",
            ),
        ],
        &[
            (
                "ChartsOfCalculationTypes",
                "ChartOfCalculationTypes",
                "CovCalculationTypes",
            ),
            ("Documents", "Document", "CovCalculationRecorder"),
            (
                "CalculationRegisters",
                "CalculationRegister",
                "CovIncludeHelpInContents_true_Calc",
            ),
            (
                "CalculationRegisters",
                "CalculationRegister",
                "CovUseStandardCommands_false_Calc",
            ),
        ],
        &[(
            "DefaultListForm",
            ibcmd_restructure::service_cache::OwnedFormRole::List,
        )],
    );
}

fn existing_file_specialty_form_owners(
    families: &[(&str, &str, &str)],
    companions: &[(&str, &str, &str)],
    roles: &[(&str, ibcmd_restructure::service_cache::OwnedFormRole)],
) {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::service_cache::OwnedFormRole::{
        List, RegisterRecord, SettingsLoad, SettingsSave,
    };
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        service_cache::{
            DB_NAMES,
            rows::{HELP_PROPS, REGISTRY, SYNONYMS},
        },
    };
    use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
    assert_eq!(
        [
            RegisterRecord.wire_code(),
            List.wire_code(),
            SettingsLoad.wire_code(),
            SettingsSave.wire_code()
        ],
        [3, 4, 10, 11]
    );
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|def| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&def.name.as_str()))
            .map(|def| (def.name.clone(), db.rows(&def.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    let cache = |base: &Path, name: &str| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        assert!(!rows.is_empty());
        rows.sort_by_key(|row| row.part_no);
        rows.into_iter()
            .flat_map(|row| row.binary)
            .collect::<Vec<_>>()
    };
    let write = |root: &Path, tree: &BTreeMap<String, Vec<u8>>| {
        for (name, data) in tree {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, data).unwrap();
        }
    };
    for (profile, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("existing-specialty-owned-managed-form");
        let public = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        let mut plain = files(&fixtures().join(fixture));
        plain.remove("ConfigDumpInfo.xml");
        let declarations = families
            .iter()
            .chain(companions)
            .map(|(_, kind, owner)| format!("<{kind}>{owner}</{kind}>"))
            .collect::<String>();
        plain.insert(
            "Configuration.xml".into(),
            String::from_utf8(plain["Configuration.xml"].clone())
                .unwrap()
                .replace("</ChildObjects>", &(declarations + "</ChildObjects>"))
                .into_bytes(),
        );
        for &(folder, _, owner) in families.iter().chain(companions) {
            let path = format!("{folder}/{owner}.xml");
            plain.insert(path.clone(), fs::read(public.join(&path)).unwrap());
        }
        let base = dir.join("base");
        let platform: std::ffi::OsString = format!("--platform={profile}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.as_os_str().to_owned());
            }
            run_without_platform(&args)
        };
        let start = dir.join("start");
        write(&start, &plain);
        ok(&run("import", Some(&start)));
        ok(&run("apply", None));
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        plain = files(&baseline);
        plain.remove("ConfigDumpInfo.xml");
        if families
            .iter()
            .any(|(_, kind, _)| *kind == "InformationRegister")
        {
            use ibcmd_filedb::{Cell, FieldKind, Mutation, open_for_write};
            let db = FileDb::open(&base).unwrap();
            let tables = db
                .tables()
                .filter(|table| table.name.to_ascii_lowercase().starts_with("_inforg"))
                .map(|table| (table.name.clone(), table.fields.clone()))
                .collect::<Vec<_>>();
            let [(table, fields)] = tables.as_slice() else {
                panic!("one independent non-periodic InformationRegister table expected")
            };
            let [field] = fields.as_slice() else {
                panic!("one string dimension expected")
            };
            assert!(
                matches!(field.kind, FieldKind::FixedString | FieldKind::VarString)
                    && !field.nullable
            );
            drop(db);
            let rows = vec![vec![Cell::String("KeepRow".into())]];
            let held = open_for_write(&base).unwrap();
            let snapshot = held.snapshot().unwrap();
            held.mutate_at_snapshot(&snapshot, &[Mutation::Rows { table, rows: &rows }])
                .unwrap();
            assert_eq!(FileDb::open(&base).unwrap().rows(table).unwrap(), rows);
        }
        let nonservice = physical(&base);
        let names = cache(&base, DB_NAMES);
        let services = |base: &Path| {
            [REGISTRY, HELP_PROPS, SYNONYMS]
                .map(|name| inflate_complete_row(&cache(base, name)).unwrap())
        };
        let before = services(&base);
        let donor = fs::read_to_string(
            public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml"),
        )
        .unwrap();
        let body =
            fs::read_to_string(public.join("CommonForms/CovBoundButtonCheck_true/Ext/Form.xml"))
                .unwrap();
        let form = "OwnSpecialtyForm";
        let mut added = plain.clone();
        let mut ids = Vec::new();
        let mut paths = Vec::new();
        for (i, &(folder, _, owner)) in families.iter().enumerate() {
            let id = uuid::Uuid::from_u128(0x817af900_0000_4000_8000_000000000000 + i as u128)
                .to_string();
            ids.push(id.clone());
            let parent = format!("{folder}/{owner}.xml");
            let descriptor = format!("{folder}/{owner}/Forms/{form}.xml");
            let form_body = format!("{folder}/{owner}/Forms/{form}/Ext/Form.xml");
            let xml = String::from_utf8(plain[&parent].clone()).unwrap();
            let changed = if xml.contains("<ChildObjects/>") {
                xml.replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>\r\n\t\t\t<Form>{form}</Form>\r\n\t\t</ChildObjects>"),
                )
            } else {
                assert!(xml.contains("\t\t</ChildObjects>"));
                xml.replace(
                    "\t\t</ChildObjects>",
                    &format!("\t\t\t<Form>{form}</Form>\r\n\t\t</ChildObjects>"),
                )
            };
            added.insert(parent, changed.into_bytes());
            added.insert(
                descriptor.clone(),
                donor
                    .replace("0bea80ba-0214-5714-8e41-451e8bbd69ea", &id)
                    .replace("CovOwnedScalarButtonCheck_true", form)
                    .into_bytes(),
            );
            added.insert(form_body.clone(), body.as_bytes().to_vec());
            paths.push((descriptor, form_body));
        }
        let role_source = |source: &BTreeMap<String, Vec<u8>>, properties: &[&str]| {
            let mut result = source.clone();
            for &(folder, kind, owner) in families {
                let parent = format!("{folder}/{owner}.xml");
                let qualified = format!("{kind}.{owner}.Form.{form}");
                let mut xml = String::from_utf8(source[&parent].clone()).unwrap();
                for (name, _) in roles {
                    xml = xml.replace(
                        &format!("<{name}>{qualified}</{name}>"),
                        &format!("<{name}/>"),
                    );
                }
                if kind == "InformationRegister" {
                    for name in ["AuxiliaryRecordForm", "AuxiliaryListForm"] {
                        xml = xml.replace(
                            &format!("<{name}>{qualified}</{name}>"),
                            &format!("<{name}/>"),
                        );
                    }
                }
                for property in properties {
                    let empty = format!("<{property}/>");
                    assert!(xml.contains(&empty));
                    xml = xml.replace(&empty, &format!("<{property}>{qualified}</{property}>"));
                }
                result.insert(parent, xml.into_bytes());
            }
            result
        };
        if let Some((property, _)) = roles.first() {
            added = role_source(&added, &[property]);
        }
        let mut edited = added.clone();
        let mut flags = added.clone();
        let mut bodyless = added.clone();
        for (descriptor, form_body) in &paths {
            let changed = body.replace("\t\t\t<Check>true</Check>\r\n", "");
            assert_ne!(changed, body);
            edited.insert(form_body.clone(), changed.as_bytes().to_vec());
            flags.insert(form_body.clone(), changed.into_bytes());
            let xml = String::from_utf8(added[descriptor].clone())
                .unwrap()
                .replace(
                    "<IncludeHelpInContents>false",
                    "<IncludeHelpInContents>true",
                );
            assert_ne!(xml.as_bytes(), added[descriptor]);
            flags.insert(descriptor.clone(), xml.into_bytes());
            bodyless.remove(form_body).unwrap();
        }
        let mut role_states = roles
            .iter()
            .skip(1)
            .map(|(property, _)| role_source(&added, &[property]))
            .collect::<Vec<_>>();
        if families
            .iter()
            .any(|(_, kind, _)| *kind == "InformationRegister")
        {
            role_states.extend([
                role_source(&added, &["DefaultRecordForm", "AuxiliaryRecordForm"]),
                role_source(&added, &["DefaultListForm", "AuxiliaryListForm"]),
            ]);
        }
        if !roles.is_empty() {
            role_states.push(role_source(&added, &[]));
        }
        let mut registry = None;
        let mut states = vec![
            (&added, true, true, false),
            (&edited, true, true, false),
            (&flags, true, true, true),
            (&added, true, true, false),
            (&bodyless, true, false, false),
            (&added, true, true, false),
        ];
        states.extend(role_states.iter().map(|tree| (tree, true, true, false)));
        if !roles.is_empty() {
            states.push((&added, true, true, false));
        }
        states.push((&plain, false, false, false));
        for (i, (expected, member, present, flags_changed)) in states.into_iter().enumerate() {
            let source = dir.join(format!("edit-{i}"));
            write(&source, expected);
            let imported = run("import", Some(&source));
            assert!(
                imported.status.success(),
                "{profile}/{i} import: {}",
                String::from_utf8_lossy(&imported.stderr)
            );
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{profile}/{i} apply: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            let out = dir.join(format!("out-{i}"));
            ok(&run("export", Some(&out)));
            let mut actual = files(&out);
            actual.remove("ConfigDumpInfo.xml");
            let delta = expected
                .keys()
                .chain(actual.keys())
                .filter(|key| expected.get(*key) != actual.get(*key))
                .collect::<BTreeSet<_>>();
            assert!(delta.is_empty(), "{profile}/{i}: {delta:?}");
            assert_eq!(physical(&base), nonservice);
            assert_eq!(cache(&base, DB_NAMES), names);
            let current = services(&base);
            if roles.is_empty() || !member {
                assert_eq!(current[1], before[1]);
            } else {
                let mut help = HelpProps::parse(&current[1]).unwrap();
                let mut assigned = 0;
                for ((folder, kind, owner), id) in families.iter().zip(&ids) {
                    let owner_source =
                        std::str::from_utf8(&expected[&format!("{folder}/{owner}.xml")]).unwrap();
                    let qualified = format!("{kind}.{owner}.Form.{form}");
                    let role = roles.iter().find_map(|(property, role)| {
                        owner_source
                            .contains(&format!("<{property}>{qualified}</{property}>"))
                            .then_some(*role)
                    });
                    let entries = help
                        .entries
                        .iter()
                        .filter(|entry| entry.key == *id)
                        .collect::<Vec<_>>();
                    if let Some(role) = role {
                        let expected_entry = HelpProps::owned_form_entry(id, role);
                        assert_eq!(entries, vec![&expected_entry]);
                        assigned += 1;
                    } else {
                        assert!(entries.is_empty());
                    }
                }
                if assigned == 0 {
                    assert_eq!(current[1], before[1]);
                }
                help.entries.retain(|entry| !ids.contains(&entry.key));
                let mut old = HelpProps::parse(&before[1]).unwrap();
                help.entries.sort_by(|a, b| a.key.cmp(&b.key));
                old.entries.sort_by(|a, b| a.key.cmp(&b.key));
                assert_eq!(help, old);
            }
            assert_eq!(current[2], before[2]);
            if !member {
                assert_eq!(current, before);
            } else if let Some(first) = &registry {
                assert_eq!(&current[0] == first, !flags_changed);
            } else {
                registry = Some(current[0].clone());
            }
            let mut db = FileDb::open(&base).unwrap();
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            let rows = db.config_rows("CONFIG").unwrap();
            drop(db);
            for id in &ids {
                assert_eq!(
                    rows.iter()
                        .any(|row| row.file_name.eq_ignore_ascii_case(id)),
                    member
                );
                assert_eq!(
                    rows.iter()
                        .any(|row| row.file_name.eq_ignore_ascii_case(&format!("{id}.0"))),
                    present
                );
            }
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

fn existing_file_owned_unreferenced_parent_forms(journal: bool, with_roles: bool) {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        service_cache::{
            DB_NAMES,
            rows::{HELP_PROPS, REGISTRY, SYNONYMS},
        },
    };
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|t| TableDefinition {
                name: t.name.clone(),
                fields: t.fields.clone(),
                indexes: t.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|d| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&d.name.as_str()))
            .map(|d| (d.name.clone(), db.rows(&d.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    let cache = |base: &Path, name: &str| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        assert!(!rows.is_empty());
        rows.sort_by_key(|row| row.part_no);
        rows.into_iter()
            .flat_map(|row| row.binary)
            .collect::<Vec<_>>()
    };
    let write = |root: &Path, tree: &BTreeMap<String, Vec<u8>>| {
        for (name, bytes) in tree {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (profile, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let navigation = journal && profile == "8.5.1.1529";
        let (folder, kind, owner, form, other_folder, other_kind, other) = if navigation {
            (
                "DocumentJournals",
                "DocumentJournal",
                "CovNavigationJournal",
                "ListForm",
                "Documents",
                "Document",
                "CovRecorder",
            )
        } else if journal {
            (
                "DocumentJournals",
                "DocumentJournal",
                "CovTemplate",
                "OwnJournalForm",
                "Documents",
                "Document",
                "CovRecorder",
            )
        } else {
            (
                "BusinessProcesses",
                "BusinessProcess",
                "CovTemplate",
                "OwnProcessForm",
                "Tasks",
                "Task",
                "CovTask",
            )
        };
        let dir = scratch("existing-unreferenced-parent-form");
        let base = dir.join("base");
        let public = repo
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        let owner_path = format!("{folder}/{owner}.xml");
        let descriptor = format!("{folder}/{owner}/Forms/{form}.xml");
        let body = format!("{folder}/{owner}/Forms/{form}/Ext/Form.xml");
        let mut plain = files(&fixtures().join(fixture));
        plain.remove("ConfigDumpInfo.xml");
        let declarations = if journal {
            format!(
                "\t\t\t<{other_kind}>{other}</{other_kind}>\r\n\t\t\t<{kind}>{owner}</{kind}>\r\n"
            )
        } else {
            format!(
                "\t\t\t<{kind}>{owner}</{kind}>\r\n\t\t\t<{other_kind}>{other}</{other_kind}>\r\n"
            )
        };
        let root = String::from_utf8(plain["Configuration.xml"].clone())
            .unwrap()
            .replace(
                "\t\t</ChildObjects>",
                &(declarations + "\t\t</ChildObjects>"),
            );
        plain.insert("Configuration.xml".into(), root.into_bytes());
        let other_path = format!("{other_folder}/{other}.xml");
        plain.insert(
            other_path.clone(),
            fs::read(public.join(other_path)).unwrap(),
        );
        let mut owner_xml = fs::read_to_string(public.join(&owner_path)).unwrap();
        if navigation {
            owner_xml = owner_xml.replace(
                "<ChildObjects>\r\n\t\t\t<Form>ListForm</Form>\r\n\t\t</ChildObjects>",
                "<ChildObjects/>",
            );
        }
        assert!(owner_xml.contains("<ChildObjects/>"));
        plain.insert(owner_path.clone(), owner_xml.into_bytes());
        let platform: std::ffi::OsString = format!("--platform={profile}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.as_os_str().to_owned());
            }
            run_without_platform(&args)
        };
        let start = dir.join("start");
        write(&start, &plain);
        ok(&run("import", Some(&start)));
        ok(&run("apply", None));
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        plain = files(&baseline);
        plain.remove("ConfigDumpInfo.xml");
        let before_physical = physical(&base);
        let before_names = cache(&base, DB_NAMES);
        let before_registry = inflate_complete_row(&cache(&base, REGISTRY)).unwrap();
        let before_help = cache(&base, HELP_PROPS);
        let before_synonyms = cache(&base, SYNONYMS);
        let qualified_form = format!("{kind}.{owner}.Form.{form}");
        let mut added = plain.clone();
        added.insert(
            owner_path.clone(),
            String::from_utf8(plain[&owner_path].clone())
                .unwrap()
                .replace(
                    "<ChildObjects/>",
                    &format!("<ChildObjects>\r\n\t\t\t<Form>{form}</Form>\r\n\t\t</ChildObjects>"),
                )
                .into_bytes(),
        );
        if navigation {
            added.insert(
                descriptor.clone(),
                fs::read(public.join(&descriptor)).unwrap(),
            );
            added.insert(body.clone(), fs::read(public.join(&body)).unwrap());
        } else {
            let donor = fs::read_to_string(
                public.join("Catalogs/CovObservedOwner/Forms/CovOwnedScalarButtonCheck_true.xml"),
            )
            .unwrap()
            .replace(
                "0bea80ba-0214-5714-8e41-451e8bbd69ea",
                "817af401-0000-4000-8000-000000000001",
            )
            .replace("CovOwnedScalarButtonCheck_true", form);
            added.insert(descriptor.clone(), donor.into_bytes());
            added.insert(
                body.clone(),
                fs::read(public.join("CommonForms/CovBoundButtonCheck_true/Ext/Form.xml")).unwrap(),
            );
        }
        if with_roles {
            added = form_role_source(&added, &owner_path, &qualified_form, "DefaultObjectForm");
        }
        let mut edited = added.clone();
        let xml = String::from_utf8(added[&body].clone()).unwrap();
        let changed = if navigation {
            xml.replace(
                "<AutoRefresh>false</AutoRefresh>",
                "<AutoRefresh>true</AutoRefresh>",
            )
        } else {
            xml.replace("\t\t\t<Check>true</Check>\r\n", "")
        };
        assert_ne!(changed.as_bytes(), added[&body]);
        edited.insert(body.clone(), changed.into_bytes());
        let mut flags = edited.clone();
        flags.insert(
            descriptor.clone(),
            String::from_utf8(added[&descriptor].clone())
                .unwrap()
                .replace(
                    "<IncludeHelpInContents>false",
                    "<IncludeHelpInContents>true",
                )
                .into_bytes(),
        );
        let mut bodyless = added.clone();
        assert!(bodyless.remove(&body).is_some());
        let role_states = if with_roles {
            [
                "DefaultChoiceForm",
                "AuxiliaryChoiceForm",
                "DefaultListForm",
                "AuxiliaryListForm",
                "AuxiliaryObjectForm",
                "DefaultObjectForm",
            ]
            .iter()
            .map(|property| form_role_source(&added, &owner_path, &qualified_form, property))
            .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut states = vec![&added, &edited, &flags, &added, &bodyless, &added];
        states.extend(role_states.iter());
        states.push(&plain);
        for (index, expected) in states.into_iter().enumerate() {
            let source = dir.join(format!("edit-{index}"));
            write(&source, expected);
            let imported = run("import", Some(&source));
            assert!(
                imported.status.success(),
                "{profile}/{index} import: {}",
                String::from_utf8_lossy(&imported.stderr)
            );
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let applied = run("apply", None);
            if !applied.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{profile}/{index}: {}",
                    String::from_utf8_lossy(&applied.stderr)
                );
            }
            assert_eq!(physical(&base), before_physical);
            assert_eq!(cache(&base, DB_NAMES), before_names);
            let current_help = cache(&base, HELP_PROPS);
            if with_roles {
                assert_standard_owned_form_help(
                    &inflate_complete_row(&before_help).unwrap(),
                    &inflate_complete_row(&current_help).unwrap(),
                    expected,
                    &owner_path,
                    "817af401-0000-4000-8000-000000000001",
                    &qualified_form,
                );
            } else {
                assert_eq!(current_help, before_help);
            }
            assert_eq!(cache(&base, SYNONYMS), before_synonyms);
            assert_eq!(
                inflate_complete_row(&cache(&base, REGISTRY)).unwrap() == before_registry,
                !expected.contains_key(&descriptor)
            );
            assert!(
                FileDb::open(&base)
                    .unwrap()
                    .config_rows("CONFIGSAVE")
                    .unwrap()
                    .is_empty()
            );
            let out = dir.join(format!("out-{index}"));
            ok(&run("export", Some(&out)));
            let mut actual = files(&out);
            actual.remove("ConfigDumpInfo.xml");
            let delta = expected
                .keys()
                .chain(actual.keys())
                .filter(|key| expected.get(*key) != actual.get(*key))
                .collect::<BTreeSet<_>>();
            assert!(delta.is_empty(), "{profile}/{index} {delta:?}");
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

fn existing_file_common_resource_lifecycle(form: bool, exchange_node: Option<bool>) {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row,
        service_cache::rows::{HELP_PROPS, REGISTRY, SYNONYMS},
    };
    let (kind, name, descriptor, body, donor) = if form {
        (
            "CommonForm",
            "CovFormType_Managed",
            "CommonForms/CovFormType_Managed.xml",
            "CommonForms/CovFormType_Managed/Ext/Form.xml",
            "CommonForms/CovBoundButtonCheck_true/Ext/Form.xml",
        )
    } else {
        (
            "CommonModule",
            "CovHandlers",
            "CommonModules/CovHandlers.xml",
            "CommonModules/CovHandlers/Ext/Module.bsl",
            "CommonModules/CovHandlers/Ext/Module.bsl",
        )
    };
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let defs = db
            .tables()
            .map(|t| TableDefinition {
                name: t.name.clone(),
                fields: t.fields.clone(),
                indexes: t.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = defs
            .iter()
            .filter(|d| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&d.name.as_str()))
            .map(|d| (d.name.clone(), db.rows(&d.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (defs, rows)
    };
    let service = |base: &Path, name: &str| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|r| r.file_name.eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        rows.sort_by_key(|r| r.part_no);
        inflate_complete_row(&rows.into_iter().flat_map(|r| r.binary).collect::<Vec<_>>()).unwrap()
    };
    let registry = |base: &Path| service(base, REGISTRY);
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (version, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("own-common-resource-membership");
        let base = dir.join("base");
        let source = dir.join("source");
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        let public = repo
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version)
            .join("combined/native");
        let mut desc = fs::read(public.join(descriptor)).unwrap();
        if form {
            let xml = String::from_utf8(desc).unwrap();
            let changed = xml.replace("<ExtendedPresentation/>", "<ExtendedPresentation>\r\n\t\t\t\t<v8:item>\r\n\t\t\t\t\t<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t<v8:content>Initial caption</v8:content>\r\n\t\t\t\t</v8:item>\r\n\t\t\t</ExtendedPresentation>");
            assert_ne!(xml, changed);
            desc = changed.into_bytes();
        }
        let owner = ibcmd_metadata_blob::parse_simple_metadata_xml_properties(&desc)
            .unwrap()
            .uuid;
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        if let Some(distributed) = exchange_node {
            let config = String::from_utf8(input["Configuration.xml"].clone()).unwrap();
            let config = config.replace(
                "\t\t</ChildObjects>",
                "\t\t\t<ExchangePlan>CovTemplate</ExchangePlan>\r\n\t\t\t<ExchangePlan>CovCodeLength_36</ExchangePlan>\r\n\t\t</ChildObjects>",
            );
            assert!(config.contains("<ExchangePlan>CovTemplate</ExchangePlan>"));
            input.insert("Configuration.xml".into(), config.into_bytes());
            let path = "ExchangePlans/CovTemplate.xml";
            let mut xml = fs::read(public.join(path)).unwrap();
            assert!(
                String::from_utf8_lossy(&xml)
                    .contains("<DistributedInfoBase>false</DistributedInfoBase>")
            );
            if distributed {
                xml = String::from_utf8(xml)
                    .unwrap()
                    .replace(
                        "<DistributedInfoBase>false</DistributedInfoBase>",
                        "<DistributedInfoBase>true</DistributedInfoBase>",
                    )
                    .into_bytes();
            }
            input.insert(path.into(), xml);
            let second = "ExchangePlans/CovCodeLength_36.xml";
            input.insert(second.into(), fs::read(public.join(second)).unwrap());
        }
        let write = |root: &Path, values: &BTreeMap<String, Vec<u8>>| {
            for (relative, bytes) in values {
                let path = root.join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
        };
        write(&source, &input);
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.to_owned().into_os_string());
            }
            run_without_platform(&args)
        };
        ok(&run("import", Some(&source)));
        ok(&run("apply", None));
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        let old_registry = registry(&base);
        let old_physical = physical(&base);
        let old_node_books = exchange_node.map(|_| {
            use ibcmd_restructure::service_cache::{DB_NAMES, rows::NAMES_TABLES};
            (service(&base, DB_NAMES), service(&base, NAMES_TABLES))
        });
        if let Some(distributed) = exchange_node {
            use ibcmd_restructure::names::{DbNames, EXCHANGE_NODE_KIND};
            let book = DbNames::parse(&old_node_books.as_ref().unwrap().0).unwrap();
            let names = book
                .numbers_of(EXCHANGE_NODE_KIND)
                .map(|n| format!("_{}{n}", EXCHANGE_NODE_KIND.to_ascii_lowercase()))
                .collect::<BTreeSet<_>>();
            assert_eq!(names.len(), 2);
            let physical_names = old_physical
                .1
                .iter()
                .filter(|(name, _)| name.to_ascii_lowercase().starts_with("_node"))
                .map(|(name, rows)| {
                    assert!(!rows.is_empty());
                    name.to_ascii_lowercase()
                })
                .collect::<BTreeSet<_>>();
            assert_eq!(physical_names, names);
            let registration = old_physical
                .1
                .iter()
                .filter(|(name, _)| name.to_ascii_uppercase().starts_with("_CONFIGCHNGR"))
                .collect::<Vec<_>>();
            assert_eq!(registration.len(), if distributed { 2 } else { 0 });
            assert!(registration.iter().all(|(_, rows)| rows.is_empty()));
        }
        let old_help = service(&base, HELP_PROPS);
        let old_synonyms = service(&base, SYNONYMS);
        let mut absent = files(&baseline);
        absent.remove("ConfigDumpInfo.xml");
        let mut empty = absent.clone();
        let config = String::from_utf8(absent["Configuration.xml"].clone()).unwrap();
        let member = format!("\t\t\t<{kind}>{name}</{kind}>\r\n");
        empty.insert(
            "Configuration.xml".into(),
            config
                .replace(
                    "\t\t</ChildObjects>",
                    &format!("{member}\t\t</ChildObjects>"),
                )
                .into_bytes(),
        );
        empty.insert(descriptor.into(), desc);
        let mut populated = empty.clone();
        populated.insert(body.into(), fs::read(public.join(donor)).unwrap());
        let mut property = populated.clone();
        let prior_descriptor = String::from_utf8(populated[descriptor].clone()).unwrap();
        let edited_descriptor = if form {
            prior_descriptor
                .replace(
                    "<UseStandardCommands>true</UseStandardCommands>",
                    "<UseStandardCommands>false</UseStandardCommands>",
                )
                .replace(
                    "<IncludeHelpInContents>false</IncludeHelpInContents>",
                    "<IncludeHelpInContents>true</IncludeHelpInContents>",
                )
                .replace("Initial caption", "Edited caption")
        } else {
            prior_descriptor.replace(
                "<ClientManagedApplication>false</ClientManagedApplication>",
                "<ClientManagedApplication>true</ClientManagedApplication>",
            )
        };
        assert_ne!(prior_descriptor, edited_descriptor);
        property.insert(descriptor.into(), edited_descriptor.into_bytes());
        let mut changed_body = property.clone();
        if form {
            let changed =
                fs::read(public.join("CommonForms/CovBoundButtonEnabled_false/Ext/Form.xml"))
                    .unwrap();
            assert_ne!(changed_body[body], changed);
            changed_body.insert(body.into(), changed);
        }
        let mut stages = vec![
            (&populated, true, true),
            (&empty, true, false),
            (&populated, true, true),
            (&property, true, true),
            (&absent, false, false),
            (&empty, true, false),
            (&populated, true, true),
            (&absent, false, false),
        ];
        if form {
            stages.insert(4, (&changed_body, true, true));
            stages.insert(5, (&property, true, true));
        }
        for (i, (expected, member, body)) in stages.into_iter().enumerate() {
            let edit = dir.join(format!("edit-{i}"));
            write(&edit, expected);
            let import = run("import", Some(&edit));
            assert!(
                import.status.success(),
                "{version} {kind} import step {i}: {}",
                String::from_utf8_lossy(&import.stderr)
            );
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let apply = run("apply", None);
            if !apply.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{version} {kind} step {i}: {}",
                    String::from_utf8_lossy(&apply.stderr)
                );
            }
            let mut db = FileDb::open(&base).unwrap();
            let rows = db.config_rows("CONFIG").unwrap();
            assert_eq!(
                rows.iter()
                    .any(|r| r.file_name.eq_ignore_ascii_case(&owner)),
                member
            );
            assert_eq!(
                rows.iter()
                    .any(|r| r.file_name.eq_ignore_ascii_case(&format!("{owner}.0"))),
                body
            );
            assert!(db.config_rows("CONFIGSAVE").unwrap().is_empty());
            drop(db);
            assert_eq!(physical(&base), old_physical);
            if let Some((dbnames, names_tables)) = &old_node_books {
                use ibcmd_restructure::service_cache::{DB_NAMES, rows::NAMES_TABLES};
                assert_eq!(&service(&base, DB_NAMES), dbnames);
                assert_eq!(&service(&base, NAMES_TABLES), names_tables);
            }
            assert_eq!(registry(&base) == old_registry, !member);
            if form {
                assert_eq!(service(&base, HELP_PROPS) == old_help, !member);
                assert_eq!(service(&base, SYNONYMS) == old_synonyms, !member);
            }
            let out = dir.join(format!("readback-{i}"));
            ok(&run("export", Some(&out)));
            let mut actual = files(&out);
            actual.remove("ConfigDumpInfo.xml");
            let delta = expected
                .keys()
                .chain(actual.keys())
                .filter(|path| expected.get(*path) != actual.get(*path))
                .collect::<BTreeSet<_>>();
            assert!(delta.is_empty(), "{version} {kind} XML step {i}: {delta:?}");
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn existing_report_main_schema_lifecycle_on_both_exact_profiles() {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    use ibcmd_restructure::service_cache::rows::{HELP_PROPS, REGISTRY};
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let definitions = db
            .tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = definitions
            .iter()
            .filter(|d| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&d.name.as_str()))
            .map(|d| (d.name.clone(), db.rows(&d.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (definitions, rows)
    };
    let service = |base: &Path, name: &str| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|row| row.file_name.eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| row.part_no);
        inflate_complete_row(
            &rows
                .into_iter()
                .flat_map(|row| row.binary)
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let report = "Reports/CovTemplate.xml";
    let template = "Reports/CovTemplate/Templates/MainSchema.xml";
    let body = "Reports/CovTemplate/Templates/MainSchema/Ext/Template.xml";
    for (version, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("own-report-main-schema-lifecycle");
        let base = dir.join("base");
        let coverage = repo
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(version);
        let mut input = files(&fixtures().join(fixture));
        input.remove("ConfigDumpInfo.xml");
        let config = String::from_utf8(input["Configuration.xml"].clone()).unwrap();
        input.insert(
            "Configuration.xml".into(),
            config
                .replace(
                    "\t\t</ChildObjects>",
                    "\t\t\t<Report>CovTemplate</Report>\r\n\t\t</ChildObjects>",
                )
                .into_bytes(),
        );
        input.insert(
            report.into(),
            fs::read(coverage.join("combined/native").join(report)).unwrap(),
        );
        let write = |root: &Path, values: &BTreeMap<String, Vec<u8>>| {
            for (relative, bytes) in values {
                let path = root.join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, bytes).unwrap();
            }
        };
        let start = dir.join("start");
        write(&start, &input);
        let platform: std::ffi::OsString = format!("--platform={version}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.to_owned().into_os_string());
            }
            run_without_platform(&args)
        };
        ok(&run("import", Some(&start)));
        ok(&run("apply", None));
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        let mut original = files(&baseline);
        let initial_physical = physical(&base);
        let initial_registry = service(&base, REGISTRY);
        let initial_help = service(&base, HELP_PROPS);
        original.remove("ConfigDumpInfo.xml");
        let mut enabled = original.clone();
        let descriptor = String::from_utf8(original[report].clone()).unwrap();
        let changed = descriptor.replace("<ChildObjects/>", "<ChildObjects>\r\n\t\t\t<Template>MainSchema</Template>\r\n\t\t</ChildObjects>")
            .replace("<MainDataCompositionSchema/>", "<MainDataCompositionSchema>Report.CovTemplate.Template.MainSchema</MainDataCompositionSchema>");
        assert_ne!(descriptor, changed);
        enabled.insert(report.into(), changed.into_bytes());
        let template_xml = fs::read_to_string(
            coverage.join("combined/native/CommonTemplates/CovEnglishComposition.xml"),
        )
        .unwrap()
        .replace("<CommonTemplate ", "<Template ")
        .replace("</CommonTemplate>", "</Template>")
        .replace(
            "<Name>CovEnglishComposition</Name>",
            "<Name>MainSchema</Name>",
        );
        enabled.insert(template.into(), template_xml.into_bytes());
        // The public donor uses the English script variant; this minimal
        // configuration is Russian. The native DCS writer localizes the
        // built-in title parameter. Author its measured Russian spelling
        // so the forward comparison remains byte-exact.
        assert!(
            String::from_utf8(original["Configuration.xml"].clone())
                .unwrap()
                .contains("<ScriptVariant>Russian</ScriptVariant>")
        );
        let schema = fs::read_to_string(
            coverage.join("combined/native/CommonTemplates/CovEnglishComposition/Ext/Template.xml"),
        )
        .unwrap();
        assert_eq!(schema.matches(">Title</dcscor:parameter>").count(), 1);
        enabled.insert(
            body.into(),
            schema
                .replace(">Title</dcscor:parameter>", ">Заголовок</dcscor:parameter>")
                .into_bytes(),
        );
        let next = dir.join("next");
        write(&next, &enabled);
        ok(&run("import", Some(&next)));
        let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
        let applied = run("apply", None);
        if !applied.status.success() {
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
            panic!(
                "{version} Report MainSchema addition: {}",
                String::from_utf8_lossy(&applied.stderr)
            );
        }
        let active = dir.join("active");
        ok(&run("export", Some(&active)));
        assert!(active.join(template).is_file() && active.join(body).is_file());
        let mut actual = files(&active);
        actual.remove("ConfigDumpInfo.xml");
        let differing = enabled
            .keys()
            .chain(actual.keys())
            .filter(|path| enabled.get(*path) != actual.get(*path))
            .collect::<std::collections::BTreeSet<_>>();
        assert!(
            differing.is_empty(),
            "{version} forward Report schema source differences: {differing:?}"
        );
        assert!(
            fs::read_to_string(active.join(report))
                .unwrap()
                .contains("Report.CovTemplate.Template.MainSchema")
        );
        assert_eq!(physical(&base), initial_physical);
        assert_ne!(service(&base, REGISTRY), initial_registry);
        assert_ne!(service(&base, HELP_PROPS), initial_help);
        assert!(
            FileDb::open(&base)
                .unwrap()
                .config_rows("CONFIGSAVE")
                .unwrap()
                .is_empty()
        );
        let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
        ok(&run("apply", None));
        assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        ok(&run("import", Some(&baseline)));
        ok(&run("apply", None));
        let reverse = dir.join("reverse");
        ok(&run("export", Some(&reverse)));
        let mut restored = files(&reverse);
        restored.remove("ConfigDumpInfo.xml");
        assert_eq!(restored, original);
        assert_eq!(physical(&base), initial_physical);
        assert_eq!(service(&base, REGISTRY), initial_registry);
        assert_eq!(service(&base, HELP_PROPS), initial_help);
        let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
        ok(&run("apply", None));
        assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
    }
}

fn physical_owned_templates_cycle(first: bool, wide: bool) {
    use ibcmd_filedb::{FileDb, TableDefinition};
    use ibcmd_restructure::configuration_service::inflate_complete_row;
    use ibcmd_restructure::service_cache::rows::{HELP_PROPS, REGISTRY};
    let physical = |base: &Path| {
        let mut db = FileDb::open(base).unwrap();
        let definitions = db
            .tables()
            .map(|table| TableDefinition {
                name: table.name.clone(),
                fields: table.fields.clone(),
                indexes: table.indexes.clone(),
            })
            .collect::<Vec<_>>();
        let rows = definitions
            .iter()
            .filter(|d| !["CONFIG", "CONFIGSAVE", "FILES", "PARAMS"].contains(&d.name.as_str()))
            .map(|d| (d.name.clone(), db.rows(&d.name).unwrap()))
            .collect::<BTreeMap<_, _>>();
        (definitions, rows)
    };
    let service = |base: &Path, name: &str| {
        let mut db = FileDb::open(base).unwrap();
        let mut rows = db
            .config_rows("PARAMS")
            .unwrap()
            .into_iter()
            .filter(|r| r.file_name.eq_ignore_ascii_case(name))
            .collect::<Vec<_>>();
        rows.sort_by_key(|r| r.part_no);
        inflate_complete_row(&rows.into_iter().flat_map(|r| r.binary).collect::<Vec<_>>()).unwrap()
    };
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (profile, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("physical-owned-templates");
        let base = dir.join("base");
        let public = repo
            .join("tests/fixtures/1c-fixtures/coverage")
            .join(profile)
            .join("combined/native");
        let mut owners = vec![
            (
                "Catalogs",
                "Catalog",
                "CovTemplate",
                "TextDocument",
                "OwnedText",
                "Template.txt",
                b"\xef\xbb\xbfOwned catalog text\r\n".as_slice(),
            ),
            (
                "Documents",
                "Document",
                "CovTemplate",
                "BinaryData",
                "OwnedBinary",
                "Template.bin",
                b"\x01\x02\x03\x00\xff".as_slice(),
            ),
        ];
        if wide {
            for (folder, family, owner) in [
                ("Enums", "Enum", "CovTemplate"),
                ("ExchangePlans", "ExchangePlan", "CovTemplate"),
                (
                    "ChartsOfCharacteristicTypes",
                    "ChartOfCharacteristicTypes",
                    "CovTemplate",
                ),
                ("ChartsOfAccounts", "ChartOfAccounts", "CovTemplate"),
                (
                    "ChartsOfCalculationTypes",
                    "ChartOfCalculationTypes",
                    "CovCalculationTypes",
                ),
                ("BusinessProcesses", "BusinessProcess", "CovTemplate"),
                ("Tasks", "Task", "CovTask"),
            ] {
                owners.push((
                    folder,
                    family,
                    owner,
                    "TextDocument",
                    "OwnedWide",
                    "Template.txt",
                    b"\xef\xbb\xbfWide owner text\r\n".as_slice(),
                ));
            }
        }
        let mut plain = files(&fixtures().join(fixture));
        plain.remove("ConfigDumpInfo.xml");
        let config = String::from_utf8(plain["Configuration.xml"].clone()).unwrap();
        let declared = owners
            .iter()
            .map(|(_, family, owner, ..)| format!("\t\t\t<{family}>{owner}</{family}>\r\n"))
            .collect::<String>();
        plain.insert(
            "Configuration.xml".into(),
            config
                .replace("\t\t</ChildObjects>", &(declared + "\t\t</ChildObjects>"))
                .into_bytes(),
        );
        for (folder, _, owner, ..) in &owners {
            let path = format!("{folder}/{owner}.xml");
            plain.insert(path.clone(), fs::read(public.join(path)).unwrap());
        }
        let enabled = |plain: &BTreeMap<String, Vec<u8>>, body: bool| {
            let mut tree = plain.clone();
            for (i, &(folder, _, owner_name, template_type, name, body_name, bytes)) in
                owners.iter().enumerate()
            {
                let owner = format!("{folder}/{owner_name}.xml");
                let descriptor = String::from_utf8(plain[&owner].clone()).unwrap();
                let mut changed = descriptor.clone();
                if let Some(at) = changed.rfind("\n\t\t</ChildObjects>") {
                    changed.insert_str(at + 1, &format!("\t\t\t<Template>{name}</Template>\r\n"));
                } else {
                    changed = changed.replace("<ChildObjects/>", &format!("<ChildObjects>\r\n\t\t\t<Template>{name}</Template>\r\n\t\t</ChildObjects>"));
                }
                assert_ne!(descriptor, changed);
                tree.insert(owner, changed.into_bytes());
                let donor = format!("CovTemplateType_{template_type}");
                let mut xml =
                    fs::read_to_string(public.join(format!("CommonTemplates/{donor}.xml")))
                        .unwrap()
                        .replace("<CommonTemplate ", "<Template ")
                        .replace("</CommonTemplate>", "</Template>")
                        .replace(
                            &format!("<Name>{donor}</Name>"),
                            &format!("<Name>{name}</Name>"),
                        );
                if wide {
                    let donor_id =
                        ibcmd_metadata_blob::parse_simple_metadata_xml_properties(xml.as_bytes())
                            .unwrap()
                            .uuid;
                    let id = uuid::Uuid::from_u128(
                        0x8178_0000_0000_4000_8000_0000_0000_0000 + i as u128,
                    )
                    .to_string();
                    xml = xml.replace(&donor_id, &id);
                }
                tree.insert(
                    format!("{folder}/{owner_name}/Templates/{name}.xml"),
                    xml.into_bytes(),
                );
                if body {
                    tree.insert(
                        format!("{folder}/{owner_name}/Templates/{name}/Ext/{body_name}"),
                        bytes.to_vec(),
                    );
                }
            }
            tree
        };
        let write = |path: &Path, values: &BTreeMap<String, Vec<u8>>| {
            for (relative, bytes) in values {
                let p = path.join(relative);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, bytes).unwrap();
            }
        };
        let platform: std::ffi::OsString = format!("--platform={profile}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform.clone(),
            "--create-database".into(),
        ]));
        let run = |command: &str, path: Option<&Path>| {
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                command.into(),
                db_path(&base),
                platform.clone(),
            ];
            if command == "apply" {
                args.extend(["--dynamic=disable".into(), "--force".into()]);
            }
            if let Some(path) = path {
                args.push(path.to_owned().into_os_string());
            }
            run_without_platform(&args)
        };
        let apply = |label: &str| {
            let staged = fs::read(base.join("1Cv8.1CD")).unwrap();
            let result = run("apply", None);
            if !result.status.success() {
                assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), staged);
                panic!(
                    "{profile}/{label}: {}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
        };
        let initial = if first {
            enabled(&plain, true)
        } else {
            plain.clone()
        };
        let start = dir.join("start");
        write(&start, &initial);
        ok(&run("import", Some(&start)));
        apply("first publication");
        let baseline = dir.join("baseline");
        ok(&run("export", Some(&baseline)));
        let mut active = files(&baseline);
        active.remove("ConfigDumpInfo.xml");
        let initial_physical = physical(&base);
        let initial_help = service(&base, HELP_PROPS);
        let initial_registry = service(&base, REGISTRY);
        if first {
            assert!(
                active.contains_key("Catalogs/CovTemplate/Templates/OwnedText/Ext/Template.txt")
            );
            assert!(
                active.contains_key("Documents/CovTemplate/Templates/OwnedBinary/Ext/Template.bin")
            );
            for (folder, _, owner_name, _, name, body_name, _) in &owners {
                assert!(active.contains_key(&format!(
                    "{folder}/{owner_name}/Templates/{name}/Ext/{body_name}"
                )));
                let owner = format!("{folder}/{owner_name}.xml");
                let text = String::from_utf8(active[&owner].clone()).unwrap();
                let changed = text
                    .replace(&format!("\t\t\t<Template>{name}</Template>\r\n"), "")
                    .replace("<ChildObjects>\r\n\t\t</ChildObjects>", "<ChildObjects/>");
                assert_ne!(text, changed);
                active.insert(owner, changed.into_bytes());
                active.retain(|p, _| !p.starts_with(&format!("{folder}/{owner_name}/Templates/")));
            }
        }
        let with = enabled(&active, true);
        let empty = enabled(&active, false);
        let mut replaced = with.clone();
        for (folder, _, owner, template_type, name, body_name, _) in &owners {
            let path = format!("{folder}/{owner}/Templates/{name}/Ext/{body_name}");
            let bytes = if *template_type == "TextDocument" {
                b"\xef\xbb\xbfReplacement body\r\n".as_slice()
            } else {
                b"\x12\x00\xfe\x34".as_slice()
            };
            assert_ne!(replaced.insert(path, bytes.to_vec()).unwrap(), bytes);
        }
        let states = if first {
            vec![
                (&replaced, true),
                (&with, true),
                (&active, false),
                (&empty, true),
                (&with, true),
            ]
        } else {
            vec![
                (&with, true),
                (&replaced, true),
                (&with, true),
                (&empty, true),
                (&with, true),
                (&active, false),
            ]
        };
        for (i, (source, member)) in states.into_iter().enumerate() {
            let path = dir.join(format!("edit-{i}"));
            write(&path, source);
            ok(&run("import", Some(&path)));
            apply("template lifecycle");
            let out = dir.join(format!("out-{i}"));
            ok(&run("export", Some(&out)));
            let mut actual = files(&out);
            actual.remove("ConfigDumpInfo.xml");
            let delta = source
                .keys()
                .chain(actual.keys())
                .filter(|p| source.get(*p) != actual.get(*p))
                .collect::<std::collections::BTreeSet<_>>();
            assert!(delta.is_empty(), "{profile}/{i}: {delta:?}");
            assert_eq!(physical(&base), initial_physical);
            assert_eq!(service(&base, HELP_PROPS), initial_help);
            assert_eq!(
                service(&base, REGISTRY) == initial_registry,
                member == first
            );
            assert!(
                FileDb::open(&base)
                    .unwrap()
                    .config_rows("CONFIGSAVE")
                    .unwrap()
                    .is_empty()
            );
            let settled = fs::read(base.join("1Cv8.1CD")).unwrap();
            ok(&run("apply", None));
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), settled);
        }
    }
}

#[test]
fn initial_physical_owned_templates_on_both_exact_profiles() {
    physical_owned_templates_cycle(true, false);
}

#[test]
fn existing_physical_owned_templates_on_both_exact_profiles() {
    physical_owned_templates_cycle(false, false);
}

#[test]
fn initial_wide_owned_templates_on_both_exact_profiles() {
    physical_owned_templates_cycle(true, true);
}

#[test]
fn existing_wide_owned_templates_on_both_exact_profiles() {
    physical_owned_templates_cycle(false, true);
}

#[test]
fn the_export_reproduces_the_platforms_export_of_the_file() {
    let dir = scratch("export");
    let db = infobase(&dir, "tiny");
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &[]);
    // The data file is read, never written.
    assert!(!ibcmd_filedb::backup_file(&db).exists());
}

#[cfg(unix)]
#[test]
fn an_import_into_an_empty_infobase_stages_the_whole_tree() {
    let dir = scratch("import-empty");
    let db = infobase(&dir, "empty");
    let output = import(&db, &fixtures().join("tiny-xml"));
    ok(&output);
    assert!(
        ibcmd_filedb::backup_file(&db).is_file(),
        "the original is kept"
    );
    let mut staged = ibcmd_filedb::FileDb::open(&db).unwrap();
    assert!(
        staged.config_rows("CONFIG").unwrap().is_empty(),
        "CONFIG is the apply's"
    );
    let rows = staged.config_rows("CONFIGSAVE").unwrap();
    for service in ["root", "version", "versions", "deleted"] {
        assert!(rows.iter().any(|row| row.file_name == service), "{service}");
    }
    assert_eq!(staged.verify_index("CONFIGSAVE").unwrap(), rows.len());
    drop(staged);
    // The export publishes a completed stage: the tree comes back, but for
    // the generation ids of ConfigDumpInfo.xml, which every import renews.
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
}

#[cfg(unix)]
#[test]
fn an_import_onto_the_same_configuration_loads_the_edit() {
    let dir = scratch("import-patch");
    let db = infobase(&dir, "tiny");
    let tree = dir.join("tree");
    for (path, bytes) in files(&fixtures().join("tiny-xml")) {
        let target = tree.join(&path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    let module = tree.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl");
    let text = fs::read(&module).unwrap();
    let edited = String::from_utf8(text)
        .unwrap()
        .replace("Возврат 42;", "Возврат 43;");
    fs::write(&module, edited).unwrap();

    let output = import(&db, &tree);
    ok(&output);
    let report = String::from_utf8_lossy(&output.stdout).to_string()
        + &String::from_utf8_lossy(&output.stderr);
    assert!(!report.contains("panicked"), "{report}");
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&tree, &out, &["ConfigDumpInfo.xml"]);
}

#[cfg(unix)]
#[test]
fn a_russian_infobase_is_imported_with_its_collation() {
    let dir = scratch("import-ru");
    let db = infobase(&dir, "ru-empty");
    ok(&import(&db, &fixtures().join("tiny-xml")));
    let mut staged = ibcmd_filedb::FileDb::open(&db).unwrap();
    assert_eq!(staged.locale(), "ru_RU");
    staged.verify_index("CONFIGSAVE").unwrap();
    drop(staged);
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
}

#[test]
fn an_infobase_in_an_unmeasured_locale_is_not_imported() {
    let dir = scratch("import-de");
    let db = infobase(&dir, "de-empty");
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let output = import(&db, &fixtures().join("tiny-xml"));
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    #[cfg(any(unix, windows))]
    assert!(stderr.contains("de_DE"), "{stderr}");
    #[cfg(not(any(unix, windows)))]
    assert!(stderr.contains("not supported on this OS"), "{stderr}");
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(fs::read_dir(&db).unwrap().count(), 1);
    // Reading it is the crate's test (`native_files.rs`): this infobase holds
    // no configuration, which the export does not publish for any storage.
}

#[test]
fn broken_files_fail_closed() {
    let dir = scratch("broken");
    let db = infobase(&dir, "tiny");
    let data = db.join("1Cv8.1CD");
    let whole = fs::read(&data).unwrap();
    for (tag, bytes) in [
        ("truncated", whole[..whole.len() / 3].to_vec()),
        ("not-a-1cd", b"PK\x03\x04 not an infobase".to_vec()),
        ("huge-object", {
            // The root object's length (page 2, offset 16) far past the file:
            // refused, not allocated (an allocation that size aborts).
            let mut bytes = whole.clone();
            bytes[2 * 8192 + 16..2 * 8192 + 24]
                .copy_from_slice(&0xFFFF_FFFF_FFFF_FF00u64.to_le_bytes());
            bytes
        }),
    ] {
        fs::write(&data, &bytes).unwrap();
        let out = dir.join(format!("xml-{tag}"));
        let output = export(&db, &out);
        assert!(!output.status.success(), "{tag}: the export succeeded");
        assert!(output.status.code().is_some(), "{tag}: killed by a signal");
        assert_ne!(output.status.code(), Some(134), "{tag}: aborted");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("panicked"), "{tag}: {stderr}");
        let output = import(&db, &fixtures().join("tiny-xml"));
        assert!(!output.status.success(), "{tag}: the import succeeded");
        assert_eq!(
            fs::read(&data).unwrap(),
            bytes,
            "{tag}: the file was changed"
        );
        assert!(!ibcmd_filedb::backup_file(&db).exists(), "{tag}");
    }
    // No infobase in the directory at all.
    let output = export(&dir.join("absent"), &dir.join("xml-absent"));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("1Cv8.1CD"));
}

/// `files` with every uuid but the fixed class ids masked: the platform
/// makes up a new configuration for an empty `Config` at each export, with
/// fresh uuids (two exports of one empty infobase differ only in them).
fn masked(root: &Path) -> BTreeMap<String, String> {
    let mask = |mut text: String| {
        for prefix in ["uuid=\"", "<xr:ObjectId>"] {
            let mut from = 0;
            while let Some(at) = text[from..].find(prefix) {
                let start = from + at + prefix.len();
                if text
                    .get(start..start + 36)
                    .is_some_and(|id| id.len() == 36 && id.matches('-').count() == 4)
                {
                    text.replace_range(start..start + 36, "U");
                }
                from = start;
            }
        }
        text
    };
    files(root)
        .into_iter()
        .map(|(path, bytes)| (path, mask(String::from_utf8(bytes).unwrap())))
        .collect()
}

fn export_empty(platform: &str, language: &str) -> (Scratch, PathBuf) {
    let dir = scratch(&format!("export-empty-{platform}-{language}"));
    let db = infobase(&dir, "empty");
    let out = dir.join("xml");
    let mut arg = std::ffi::OsString::from("--platform=");
    arg.push(platform);
    ok(&Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("IBCMD_RS_LANGUAGE", language)
        .args(["infobase", "config", "export"])
        .arg(db_path(&db))
        .arg(arg)
        .arg(&out)
        .output()
        .unwrap());
    (dir, out)
}

#[test]
fn an_infobase_without_a_configuration_exports_the_default_one() {
    // `empty-xml-*`: the platform's export of an empty infobase (8.5.1.1529
    // ibcmd, 8.3.27.2214 Designer), interface language Russian (#469).
    for (platform, expected) in [("8.3.27", "empty-xml-8.3.27"), ("8.5.1", "empty-xml-8.5.1")] {
        let (_dir, out) = export_empty(platform, "ru");
        assert_eq!(
            masked(&fixtures().join(expected)),
            masked(&out),
            "{platform}"
        );
    }
    // An English interface (8.5.1.1150 on Linux): `tiny-source` is that
    // export with one common module added.
    let (_dir, out) = export_empty("8.5.1", "en");
    let mut expected = masked(&fixtures().join("tiny-source"));
    expected.retain(|path, _| !path.starts_with("CommonModules"));
    let configuration = expected.get_mut("Configuration.xml").unwrap();
    *configuration = configuration.replace(
        "\t\t\t<CommonModule>ФайловаяБазаПроверка</CommonModule>\r\n",
        "",
    );
    let mut actual = masked(&out);
    actual.remove("ConfigDumpInfo.xml");
    assert_eq!(expected, actual);
}

#[test]
fn empty_configuration_uses_the_selected_1c_language_context() {
    let dir = scratch("export-empty-language-context");
    let db = infobase(&dir, "empty");
    let conf = dir.join("conf.cfg");
    for platform in ["8.3.27", "8.5.1"] {
        let (_ru, ru) = export_empty(platform, "ru");
        let (_en, en) = export_empty(platform, "en");
        for (case, settings, locale, explicit, expected) in [
            (
                "ru",
                "\u{feff}OtherKey=x\r\nSystemLanguage=RU\r\n",
                "en_US.UTF-8",
                None,
                &ru,
            ),
            ("en", " SystemLanguage = EN\n", "ru_RU.UTF-8", None, &en),
            (
                "override",
                "SystemLanguage=RU\n",
                "ru_RU.UTF-8",
                Some("en"),
                &en,
            ),
        ] {
            fs::write(&conf, settings).unwrap();
            let out = dir.join(format!("{platform}-{case}"));
            let mut command = empty_export_with_context(&db, &out, platform, &conf, locale);
            if let Some(value) = explicit {
                command.env("IBCMD_RS_LANGUAGE", value);
            }
            ok(&command.output().unwrap());
            assert_eq!(masked(expected), masked(&out), "{platform} {case}");
        }
    }

    #[cfg(not(windows))]
    for (case, settings, locale, language) in [
        ("system", "SystemLanguage=System\n", "ru_RU.UTF-8", "ru"),
        ("absent", "OtherKey=x\n", "en_US.UTF-8", "en"),
    ] {
        fs::write(&conf, settings).unwrap();
        let out = dir.join(case);
        ok(
            &empty_export_with_context(&db, &out, "8.5.1", &conf, locale)
                .output()
                .unwrap(),
        );
        let (_expected_dir, expected) = export_empty("8.5.1", language);
        assert_eq!(masked(&expected), masked(&out), "{case}");
    }
}

#[test]
fn an_invalid_empty_configuration_language_context_fails_before_output() {
    let dir = scratch("export-empty-bad-language-context");
    let db = infobase(&dir, "empty");
    let conf = dir.join("conf.cfg");
    for (case, settings) in [
        ("missing", None),
        ("duplicate", Some("SystemLanguage=ru\nSystemLanguage=en\n")),
        ("unsupported", Some("SystemLanguage=de\n")),
    ] {
        if let Some(settings) = settings {
            fs::write(&conf, settings).unwrap();
        }
        let out = dir.join(case);
        let result = empty_export_with_context(&db, &out, "8.5.1", &conf, "en_US.UTF-8")
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "{case}");
        assert!(stderr.contains("conf.cfg"), "{case}: {stderr}");
        assert!(files(&out).is_empty(), "{case}");
    }
}

#[test]
fn an_invalid_empty_configuration_language_context_preserves_overwritten_files() {
    let dir = scratch("export-empty-language-overwrite");
    let conf = dir.join("absent.cfg");
    let out = dir.join("out");
    fs::create_dir(&out).unwrap();
    let sentinel = out.join("existing.txt");
    fs::write(&sentinel, b"existing output").unwrap();

    for (fixture, succeeds) in [("empty", false), ("tiny", true)] {
        let db = infobase(&dir, fixture);
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env_remove("IBCMD_RS_LANGUAGE")
            .env("IBCMD_RS_1C_CONF", &conf)
            .args([
                "mssql-dump-config",
                "--main-configuration",
                "--source-version=2.21",
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--overwrite",
                "--file-infobase",
            ])
            .arg(&db)
            .arg("--output-dir")
            .arg(&out)
            .output()
            .unwrap();
        if succeeds {
            ok(&result);
            assert!(!sentinel.exists());
            assert!(out.join("Configuration.xml").is_file());
        } else {
            assert!(!result.status.success());
            assert!(String::from_utf8_lossy(&result.stderr).contains("absent.cfg"));
            assert_eq!(
                files(&out),
                BTreeMap::from([("existing.txt".to_owned(), b"existing output".to_vec())])
            );
        }
    }
}

fn empty_export_with_context(
    db: &Path,
    output: &Path,
    platform: &str,
    config: &Path,
    locale: &str,
) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .env_remove("IBCMD_RS_LANGUAGE")
        .env("IBCMD_RS_1C_CONF", config)
        .env("LC_ALL", locale)
        .env("LANG", locale)
        .args(["infobase", "config", "export"])
        .arg(db_path(db))
        .arg(format!("--platform={platform}"))
        .arg(output);
    command
}

#[test]
fn empty_configuration_supports_base_and_sync_exports() {
    let (_base_dir, base_out) = export_empty("8.5.1", "en");
    let base = base_out.join("ConfigDumpInfo.xml");
    for (tag, use_base, sync) in [
        ("base", true, false),
        ("sync", false, true),
        ("base-sync", true, true),
    ] {
        let dir = scratch(&format!("empty-{tag}"));
        let db = infobase(&dir, "empty");
        let out = dir.join("xml");
        if sync {
            fs::create_dir_all(out.join("Catalogs")).unwrap();
            fs::write(out.join("Catalogs/Stale.xml"), "obsolete").unwrap();
            fs::write(out.join("notes.txt"), "keep me").unwrap();
        }
        let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        // Native infobase export has a distinct no-op protocol. The custom
        // source exporter retains independent --base/--sync composition.
        command
            .env("IBCMD_RS_LANGUAGE", "en")
            .args([
                "mssql-dump-config",
                "--main-configuration",
                "--source-version=2.21",
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--file-infobase",
            ])
            .arg(&db)
            .arg("--output-dir")
            .arg(&out);
        if use_base {
            command.arg("--base").arg(&base);
        }
        if sync {
            command.arg("--sync");
        }
        ok(&command.output().unwrap());
        let mut actual = masked(&out);
        // The custom CLI additionally emits its diagnostic manifest; compare
        // every configuration file against the native default XML as before.
        assert!(actual.remove("manifest.json").is_some());
        if sync {
            assert_eq!(actual.remove("notes.txt").as_deref(), Some("keep me"));
            assert!(!out.join("Catalogs/Stale.xml").exists());
        }
        assert_eq!(masked(&base_out), actual, "{tag}");
    }
}

#[test]
fn an_empty_row_folder_exports_the_same_native_default_as_an_empty_infobase() {
    for (platform, version, language) in [
        ("8.3.27", "2.20", "ru"),
        ("8.5.1", "2.21", "ru"),
        ("8.5.1", "2.21", "en"),
    ] {
        let (_file_dir, file_export) = export_empty(platform, language);
        let dir = scratch(&format!("empty-rows-{version}-{language}"));
        let rows = dir.join("rows");
        let out = dir.join("xml");
        fs::create_dir(&rows).unwrap();
        let run = |out: &Path| {
            Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
                .env("IBCMD_RS_LANGUAGE", language)
                .env("LANG", "en_US.UTF-8")
                .env("LC_ALL", "en_US.UTF-8")
                .args([
                    "mssql-dump-config",
                    "--source-version",
                    version,
                    "--rows-dir",
                ])
                .arg(&rows)
                .args([
                    "--extract-metadata-xml",
                    "--extract-module-text",
                    "--no-binary-rows",
                    "-o",
                ])
                .arg(out)
                .output()
                .unwrap()
        };
        ok(&run(&out));
        let mut actual = masked(&out);
        let manifest: serde_json::Value =
            serde_json::from_str(&actual.remove("manifest.json").unwrap()).unwrap();
        assert_eq!(manifest["tables"].as_array().unwrap().len(), 1);
        assert_eq!(manifest["tables"][0]["rows"], serde_json::json!([]));
        assert_eq!(manifest["source_assets"]["status"], "complete");
        assert_eq!(manifest["source_assets"]["expected"], 0);
        assert_eq!(actual, masked(&file_export), "{version}/{language}");
        assert_eq!(files(&out).len(), 4); // Three source files plus the dump's diagnostic manifest.
        // Unknown files do not turn a malformed snapshot into an empty Config.
        fs::write(rows.join("unrecognized.bin"), b"not a stored row").unwrap();
        let bad = dir.join("bad");
        assert!(!run(&bad).status.success());
        assert!(!bad.join("Configuration.xml").exists());
    }
}

#[test]
fn empty_configuration_has_complete_zero_inventories() {
    let dir = scratch("empty-completeness");
    let db = infobase(&dir, "empty");
    let out = dir.join("xml");
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .env("IBCMD_RS_LANGUAGE", "en")
        .args([
            "mssql-dump-config",
            "--main-configuration",
            "--extract-metadata-xml",
            "--extract-module-text",
            "--no-binary-rows",
            "--require-complete-source-assets",
            "--require-complete-root-metadata",
            "--platform=8.5.1",
        ])
        .arg("--file-infobase")
        .arg(&db)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    ok(&output);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let assets = &report["source_assets"];
    assert_eq!(assets["scope"], "full");
    assert_eq!(assets["status"], "complete");
    assert_eq!(assets["candidate_set_complete"], true);
    assert_eq!(assets["expected"], 0);
    assert!(out.join("Configuration.xml").is_file());
}

fn rows_export_with_context(rows: &Path, out: &Path, version: &str, conf: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .env_remove("IBCMD_RS_LANGUAGE")
        .env("IBCMD_RS_1C_CONF", conf)
        .args([
            "mssql-dump-config",
            "--extract-metadata-xml",
            "--extract-module-text",
            "--no-binary-rows",
            "--source-version",
            version,
            "--rows-dir",
        ])
        .arg(rows)
        .arg("--output-dir")
        .arg(out);
    command
}

#[test]
fn empty_rows_use_selected_language_context_before_os_fallback() {
    for (platform, version) in [("8.3.27", "2.20"), ("8.5.1", "2.21")] {
        for (language, locale) in [("ru", "en_US.UTF-8"), ("en", "ru_RU.UTF-8")] {
            let dir = scratch("rows-language-context");
            let rows = dir.join("rows");
            fs::create_dir(&rows).unwrap();
            let conf = dir.join("conf.cfg");
            fs::write(&conf, format!("SystemLanguage={language}\n")).unwrap();
            let out = dir.join("xml");
            ok(&rows_export_with_context(&rows, &out, version, &conf)
                .env("LANG", locale)
                .env("LC_ALL", locale)
                .output()
                .unwrap());
            let mut actual = masked(&out);
            let manifest: serde_json::Value =
                serde_json::from_str(&actual.remove("manifest.json").unwrap()).unwrap();
            assert_eq!(manifest["tables"].as_array().unwrap().len(), 1);
            assert_eq!(manifest["tables"][0]["rows"], serde_json::json!([]));
            assert_eq!(manifest["source_assets"]["status"], "complete");
            assert_eq!(manifest["source_assets"]["expected"], 0);
            let (_reference, expected) = export_empty(platform, language);
            assert_eq!(actual, masked(&expected), "{version}/{language}");
        }
    }
}

#[test]
fn invalid_rows_language_context_preserves_the_whole_overwritten_tree() {
    for version in ["2.20", "2.21"] {
        let dir = scratch("rows-language-refusal");
        let rows = dir.join("rows");
        fs::create_dir(&rows).unwrap();
        let conf = dir.join("conf.cfg");
        let out = dir.join("xml");
        fs::create_dir_all(out.join("nested")).unwrap();
        fs::write(out.join("existing.txt"), b"existing output").unwrap();
        fs::write(out.join("nested/data.bin"), [0, 255, 17]).unwrap();
        let before = files(&out);
        for settings in [
            None,
            Some("SystemLanguage=ru\nSystemLanguage=en\n"),
            Some("SystemLanguage=de\n"),
        ] {
            if let Some(settings) = settings {
                fs::write(&conf, settings).unwrap();
            }
            let result = rows_export_with_context(&rows, &out, version, &conf)
                .arg("--overwrite")
                .output()
                .unwrap();
            assert!(!result.status.success());
            assert!(String::from_utf8_lossy(&result.stderr).contains("conf.cfg"));
            assert_eq!(files(&out), before, "{version}/{settings:?}");
        }
        fs::remove_file(&conf).unwrap();
        let platform = if version == "2.20" { "8.3.27" } else { "8.5.1" };
        for language in ["ru", "en"] {
            let overridden = dir.join(language);
            ok(
                &rows_export_with_context(&rows, &overridden, version, &conf)
                    .env("IBCMD_RS_LANGUAGE", language)
                    .output()
                    .unwrap(),
            );
            let mut actual = masked(&overridden);
            assert!(actual.remove("manifest.json").is_some());
            let (_reference, expected) = export_empty(platform, language);
            assert_eq!(actual, masked(&expected), "{version}/{language}");
        }
    }
}

#[test]
fn nonempty_and_completed_file_states_ignore_default_language_context() {
    for name in ["tiny", "empty"] {
        let dir = scratch("stored-language-context");
        let db = infobase(&dir, name);
        if name == "empty" {
            ok(&import(&db, &fixtures().join("tiny-xml")));
        }
        let out = dir.join("xml");
        ok(&Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .env_remove("IBCMD_RS_LANGUAGE")
            .env("IBCMD_RS_1C_CONF", dir.join("absent.cfg"))
            .args(["infobase", "config", "export", "--platform=8.5.1"])
            .arg(db_path(&db))
            .arg(&out)
            .output()
            .unwrap());
        let ignored = if name == "empty" {
            &["ConfigDumpInfo.xml"][..]
        } else {
            &[][..]
        };
        assert_same_tree(&fixtures().join("tiny-xml"), &out, ignored);
    }
}

fn save(db: &Path, cf: &Path, database_configuration: bool) -> Output {
    let mut args: Vec<&std::ffi::OsStr> =
        vec!["infobase".as_ref(), "config".as_ref(), "save".as_ref()];
    let path = db_path(db);
    args.push(&path);
    if database_configuration {
        args.push("--db".as_ref());
    }
    args.push(cf.as_os_str());
    run(&args)
}

#[test]
fn public_file_config_save_preserves_high_expansion_stage_and_database_rows() {
    use ibcmd_core::{
        artifact::StorageProfileId, limits::ResourceLimits, source_policy::SourceOperationPolicy,
    };
    use ibcmd_v8::format::Revision;

    for (platform, fixture) in [
        ("8.3.27.2214", "empty-xml-8.3.27"),
        ("8.5.1.1529", "empty-xml-8.5.1"),
    ] {
        let dir = scratch("public-save-high-expansion");
        let (source, body) = base_free_text_template_source(&dir, platform, fixture);
        let base = dir.join("base");
        let platform_arg: std::ffi::OsString = format!("--platform={platform}").into();
        ok(&run_without_platform(&[
            "infobase".into(),
            "create".into(),
            db_path(&base),
            platform_arg.clone(),
            "--create-database".into(),
        ]));
        let import = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "import".into(),
                db_path(&base),
                platform_arg.clone(),
                source.clone().into_os_string(),
            ])
        };
        let apply = || {
            run_without_platform(&[
                "infobase".into(),
                "config".into(),
                "apply".into(),
                db_path(&base),
                platform_arg.clone(),
                "--dynamic=disable".into(),
                "--force".into(),
            ])
        };
        let save_cf = |target: &Path, database: bool| {
            let before_image = fs::read(base.join("1Cv8.1CD")).unwrap();
            let backup = ibcmd_filedb::backup_file(&base);
            let before_backup = fs::read(&backup).ok();
            let mut args = vec![
                "infobase".into(),
                "config".into(),
                "save".into(),
                db_path(&base),
                platform_arg.clone(),
            ];
            if database {
                args.push("--db".into());
            }
            args.push(target.as_os_str().to_owned());
            let result = run_without_platform(&args);
            assert_eq!(fs::read(base.join("1Cv8.1CD")).unwrap(), before_image);
            assert_eq!(fs::read(&backup).ok(), before_backup);
            result
        };
        let assert_cf = |cf: &Path, table: &str, text: &[u8]| {
            let archive = ibcmd_cf::archive::decode_packed_archive_with_policy(
                fs::File::open(cf).unwrap(),
                ResourceLimits::for_input_bytes(fs::metadata(cf).unwrap().len()),
                StorageProfileId::parse("storage:save-source-test").unwrap(),
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(archive.metadata().revision(), Revision::Format15);
            assert_eq!(
                archive.metadata().storage_version() as usize,
                archive.entries().len()
            );
            assert!(
                archive
                    .entries()
                    .windows(2)
                    .all(|pair| pair[0].name() < pair[1].name())
            );
            let packed = archive
                .entries()
                .iter()
                .map(|entry| (entry.name(), entry.payload()))
                .collect::<BTreeMap<_, _>>();
            let physical = ibcmd_filedb::FileDb::open(&base)
                .unwrap()
                .config_rows(table)
                .unwrap();
            let mut groups = BTreeMap::<String, Vec<ibcmd_filedb::ConfigRow>>::new();
            for part in physical {
                groups.entry(part.file_name.clone()).or_default().push(part);
            }
            for (name, mut parts) in groups {
                parts.sort_unstable_by_key(|part| part.part_no);
                let bytes = parts
                    .iter()
                    .flat_map(|part| part.binary.iter().copied())
                    .collect::<Vec<_>>();
                assert!(
                    parts
                        .iter()
                        .enumerate()
                        .all(|(index, part)| part.part_no as usize == index
                            && part.data_size as usize == bytes.len())
                );
                assert_eq!(
                    packed.get(name.as_str()).copied(),
                    Some(bytes.as_slice()),
                    "{platform} {table} {name}"
                );
            }
            let body = packed[TEXT_TEMPLATE_KEY];
            assert!(text.len() > 200 * body.len());
            assert_eq!(ibcmd_module_blob::inflate_raw(body).unwrap(), text);
        };

        let large = high_expansion_text();
        fs::write(&body, &large).unwrap();
        ok(&import());
        let main = dir.join("saved-main.cf");
        fs::write(&main, b"previous output").unwrap();
        ok(&save_cf(&main, false));
        assert_cf(&main, "CONFIGSAVE", &large);

        ok(&apply());
        let active = dir.join("saved-active.cf");
        ok(&save_cf(&active, true));
        assert_cf(&active, "CONFIG", &large);
        ok(&save_cf(&main, false));
        assert_cf(&main, "CONFIG", &large);
        assert_eq!(fs::read(&main).unwrap(), fs::read(&active).unwrap());

        // While a later complete stage is present, --db must still save the
        // previous large active body; the main route publishes the new one.
        let mut edited = large.clone();
        *edited.last_mut().unwrap() = b'Y';
        fs::write(&body, &edited).unwrap();
        ok(&import());
        ok(&save_cf(&main, false));
        assert_cf(&main, "CONFIGSAVE", &edited);
        ok(&save_cf(&active, true));
        assert_cf(&active, "CONFIG", &large);
        assert!(!save_cf(&base.join("1Cv8.1CD"), false).status.success());
    }
}

#[test]
fn a_file_infobase_is_saved_as_a_cf_of_its_configuration() {
    // #352: the .cf holds the rows the file stores; its export is the
    // platform's export of the file (`tiny-xml`).
    let dir = scratch("save");
    let db = infobase(&dir, "tiny");
    for database_configuration in [false, true] {
        let cf = dir.join(format!("saved-{database_configuration}.cf"));
        fs::write(&cf, b"previous saved output").unwrap();
        let output = save(&db, &cf, database_configuration);
        ok(&output);
        assert_eq!(
            String::from_utf8(output.stdout)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            [
                "[INFO] Сохранение конфигурации в файл...",
                &format!(
                    "[INFO] Сохранение конфигурации в файл успешно завершено: {}",
                    cf.display()
                ),
            ]
        );
        let out = dir.join(format!("xml-{database_configuration}"));
        ok(&run(&[
            "cf".as_ref(),
            "export".as_ref(),
            cf.as_os_str(),
            out.as_os_str(),
            "--platform".as_ref(),
            "8.5.1".as_ref(),
        ]));
        assert_same_tree(&fixtures().join("tiny-xml"), &out, &[]);
    }
    assert!(!ibcmd_filedb::backup_file(&db).exists());
}

#[test]
fn a_completed_file_stage_is_saved_with_its_deleted_row() {
    let dir = scratch("save-completed-stage");
    for name in ["empty", "tiny"] {
        let db = infobase(&dir, name);
        ok(&import(&db, &fixtures().join("tiny-xml")));
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        let cf = dir.join(format!("staged-{name}.cf"));
        ok(&save(&db, &cf, false));
        let archive = ibcmd_cf::archive::decode_packed_archive(
            fs::File::open(&cf).unwrap(),
            ibcmd_core::limits::ResourceLimits::for_input_bytes(fs::metadata(&cf).unwrap().len()),
            ibcmd_core::artifact::StorageProfileId::parse("storage:test").unwrap(),
        )
        .unwrap();
        let (_, _, entries) = archive.into_parts();
        let entries: BTreeMap<_, _> = entries
            .into_iter()
            .map(|entry| entry.into_parts())
            .collect();
        let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
        for row in source.config_rows("CONFIGSAVE").unwrap() {
            assert_eq!(
                entries.get(&row.file_name),
                Some(&row.binary),
                "{}",
                row.file_name
            );
        }
        drop(source);
        let out = dir.join(format!("xml-staged-{name}"));
        ok(&run(&[
            "cf".as_ref(),
            "export".as_ref(),
            cf.as_os_str(),
            out.as_os_str(),
            "--platform".as_ref(),
            "8.5.1".as_ref(),
        ]));
        assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
        assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    }
}

#[test]
fn saving_a_file_infobase_refuses_unfinished_stored_config() {
    let dir = scratch("save-unfinished-config");
    for completed_stage in [false, true] {
        let db = infobase(&dir.join(format!("stage-{completed_stage}")), "tiny");
        if completed_stage {
            ok(&import(&db, &fixtures().join("tiny-xml")));
            // This disposable fixture is deliberately rewritten below.
            fs::remove_file(ibcmd_filedb::backup_file(&db)).unwrap();
        }
        let mut source = ibcmd_filedb::FileDb::open(&db).unwrap();
        let mut rows = source.config_rows("CONFIG").unwrap();
        drop(source);
        let mut unfinished = rows[0].clone();
        unfinished.file_name = "deleted".to_string();
        rows.push(unfinished);
        ibcmd_filedb::replace_config_table(&db, "CONFIG", &rows).unwrap();
        let before = fs::read(db.join("1Cv8.1CD")).unwrap();
        for database_configuration in [false, true] {
            let cf = dir.join(format!(
                "unfinished-{completed_stage}-{database_configuration}.cf"
            ));
            let output = save(&db, &cf, database_configuration);
            assert!(!output.status.success());
            assert!(String::from_utf8_lossy(&output.stderr).contains("deleted"));
            assert!(!cf.exists());
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
        }
    }
}

#[test]
fn saving_a_file_infobase_refuses_the_source_file_and_its_aliases() {
    let dir = scratch("save-source-identity");
    let db = infobase(&dir, "tiny");
    let data = db.join("1Cv8.1CD");
    let before = fs::read(&data).unwrap();
    let alias = dir.join("hard-link.cf");
    fs::hard_link(&data, &alias).unwrap();
    let destinations = vec![data.clone(), alias.clone()];
    #[cfg(unix)]
    let destinations = {
        let mut destinations = destinations;
        let symlink = dir.join("symlink.cf");
        std::os::unix::fs::symlink(&data, &symlink).unwrap();
        destinations.push(symlink);
        destinations
    };
    for source in [&db, &data] {
        for destination in &destinations {
            for database_configuration in [false, true] {
                let output = save(source, destination, database_configuration);
                assert!(
                    !output.status.success(),
                    "source was accepted as output: {destination:?}"
                );
                assert!(String::from_utf8_lossy(&output.stderr).contains("source infobase"));
                assert_eq!(fs::read(&data).unwrap(), before);
                assert_eq!(fs::read(&alias).unwrap(), before);
            }
        }
    }
    assert!(!ibcmd_filedb::backup_file(&db).exists());
}

#[test]
fn an_exact_build_named_for_the_export_spells_its_own_defaults() {
    // 8.5.1.1529 writes `ButtonImportance` `Main` on a default button whose
    // record names no importance of its own; the release 8.5.1 keeps the
    // oldest build's spelling (`default-button-xml`).
    let dir = scratch("exact-build");
    let db = infobase(&dir, "default-button");
    let out = dir.join("xml");
    ok(&run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        &db_path(&db),
        "--platform=8.5.1.1529".as_ref(),
        out.as_os_str(),
    ]));
    assert_same_tree(&fixtures().join("default-button-xml"), &out, &[]);
}

#[test]
fn an_exact_build_from_settings_spells_its_own_defaults() {
    let dir = scratch("exact-build-settings");
    let db = infobase(&dir, "default-button");
    let out = dir.join("xml");
    let settings = dir.join("settings.json");
    fs::write(&settings, r#"{"platform-version":"8.5.1.1529"}"#).unwrap();
    ok(&run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        &db_path(&db),
        "--settings".as_ref(),
        settings.as_os_str(),
        out.as_os_str(),
    ]));
    assert_same_tree(&fixtures().join("default-button-xml"), &out, &[]);
}

#[test]
fn an_unknown_settings_build_is_refused_before_export() {
    let dir = scratch("unknown-build-settings");
    let db = infobase(&dir, "default-button");
    let out = dir.join("xml");
    let settings = dir.join("settings.json");
    fs::write(&settings, r#"{"platform-version":"8.5.1.9999"}"#).unwrap();
    let output = run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        &db_path(&db),
        "--source-version=2.21".as_ref(),
        "--settings".as_ref(),
        settings.as_os_str(),
        out.as_os_str(),
    ]);
    assert!(!output.status.success());
    assert!(!out.exists());
}

#[test]
fn a_cf_loaded_into_a_file_infobase_is_staged_whole() {
    // #353: the .cf's elements staged in CONFIGSAVE as they are; the export
    // publishes the stage, which is `tiny-source` (the versions of
    // `ConfigDumpInfo.xml` are those of the infobase the file was saved of).
    let dir = scratch("load-cf");
    let db = infobase(&dir, "empty");
    let report = dir.join("report.json");
    let mut report_arg = std::ffi::OsString::from("--report=");
    report_arg.push(&report);
    ok(&run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "load".as_ref(),
        &db_path(&db),
        &report_arg,
        fixtures().join("tiny.cf").as_os_str(),
    ]));
    assert!(ibcmd_filedb::backup_file(&db).is_file());
    let report: serde_json::Value = serde_json::from_slice(&fs::read(&report).unwrap()).unwrap();
    let text = report.to_string();
    assert!(text.contains("\"format\":\"cf\""), "{text}");
    assert!(
        text.contains("\"operation\":\"infobase config load\""),
        "{text}"
    );
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
}

#[test]
fn a_complete_high_compression_cf_module_loads_without_platform_tools() {
    use ibcmd_cf::archive::decode_packed_archive;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_restructure::{
        brace::{NIL_UUID, parse_row_strict},
        configuration_service::{inflate_complete_row, parse_versions_plain},
    };
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    let dir = scratch("load-cf-source-policy");
    let source = fs::File::open(fixtures().join("tiny.cf")).unwrap();
    let limits = ResourceLimits::for_input_bytes(source.metadata().unwrap().len());
    let archive = decode_packed_archive(
        source,
        limits,
        StorageProfileId::parse("storage:test").unwrap(),
    )
    .unwrap();
    let (metadata, _, packed) = archive.into_parts();
    let mut entries = packed
        .into_iter()
        .map(|entry| entry.into_parts())
        .collect::<BTreeMap<_, _>>();
    // The retained clean-room fixture's CommonModule owns this module row.
    let module_key = "6d1c2a0e-1cd0-4f00-9a00-000000000001.0";
    // BOM-prefixed direct module text is an existing native CommonModule body
    // layout (module-blob's retained plain-text-module-body evidence).
    let small = "\u{feff}// control\r\n";
    let small_blob = ibcmd_module_blob::pack_raw_deflated_blob_from_bytes(small.as_bytes())
        .unwrap()
        .blob;
    let mut small_entries = entries.clone();
    small_entries.insert(module_key.to_owned(), small_blob);
    let small_doc = Format15Document::new(
        metadata.storage_version(),
        small_entries
            .iter()
            .map(|(name, bytes)| Format15Element::named(name, Some(bytes.clone())))
            .collect(),
    );
    let small_input = dir.join("control.cf");
    fs::write(&small_input, write_format15_to_vec(&small_doc).unwrap()).unwrap();
    let db = infobase(&dir, "empty");
    ok(&run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "load".into(),
        db_path(&db),
        small_input.into_os_string(),
    ]));
    let text = format!("\u{feff}{}", "// source resource policy\r\n".repeat(90_000));
    let module = ibcmd_module_blob::pack_raw_deflated_blob_from_bytes(text.as_bytes()).unwrap();
    assert!(
        text.len() > module.blob.len() * 200,
        "ratio {}/{}",
        text.len(),
        module.blob.len()
    );
    entries.insert(module_key.to_owned(), module.blob);
    let versions = ibcmd_module_blob::patch_versions_blob_bytes(
        &entries["versions"],
        &[module_key.to_owned()],
        true,
    )
    .unwrap();
    entries.insert("versions".to_owned(), versions.blob);
    let document = Format15Document::new(
        metadata.storage_version(),
        entries
            .iter()
            .map(|(name, bytes)| Format15Element::named(name, Some(bytes.clone())))
            .collect(),
    );
    let input = dir.join("source.cf");
    fs::write(&input, write_format15_to_vec(&document).unwrap()).unwrap();
    let output = run_without_platform(&[
        "infobase".into(),
        "config".into(),
        "load".into(),
        db_path(&db),
        input.as_os_str().to_owned(),
    ]);
    ok(&output);
    assert!(ibcmd_filedb::backup_file(&db).is_file());
    let mut stored = ibcmd_filedb::FileDb::open(&db).unwrap();
    let rows = stored.config_rows("CONFIGSAVE").unwrap();
    // File staging also writes its deletion list; the empty target has no
    // deleted objects. Every physical archive entry is present exactly once.
    let expected_names = entries
        .keys()
        .cloned()
        .chain(["deleted".to_owned()])
        .collect::<BTreeSet<_>>();
    assert_eq!(rows.len(), expected_names.len());
    assert_eq!(
        rows.iter()
            .map(|row| row.file_name.clone())
            .collect::<BTreeSet<_>>(),
        expected_names
    );
    let deleted = rows.iter().find(|row| row.file_name == "deleted").unwrap();
    assert!(
        ibcmd_module_blob::parse_deleted_plain(&inflate_complete_row(&deleted.binary).unwrap())
            .unwrap()
            .is_empty()
    );
    for (name, expected) in &entries {
        let actual = rows.iter().find(|row| &row.file_name == name).unwrap();
        assert_eq!(actual.part_no, 0, "{name}");
        assert_eq!(actual.data_size, actual.binary.len() as u64, "{name}");
        if name == "versions" {
            // Native config load expands this exact tiny.cf archive's five
            // counted pairs into the database's eight. The input generation
            // and every ordinary entry remain unchanged; omitted root/version
            // receive the nil identity and only the embedded versions row
            // is assigned a fresh identity (cf-native-archive-versions-20261203).
            let original = inflate_complete_row(expected).unwrap();
            let stored = inflate_complete_row(&actual.binary).unwrap();
            parse_row_strict(&original).unwrap();
            parse_row_strict(&stored).unwrap();
            let archive_versions = parse_versions_plain(&original).unwrap();
            let staged_versions = parse_versions_plain(&stored).unwrap();
            assert_eq!(archive_versions.entries.len() + 1, 5);
            assert_eq!(staged_versions.entries.len() + 1, 8);
            assert_eq!(staged_versions.generation, archive_versions.generation);
            let mut expected = archive_versions.entries;
            assert!(
                expected
                    .insert("root".to_owned(), NIL_UUID.to_owned())
                    .is_none()
            );
            assert!(
                expected
                    .insert("version".to_owned(), NIL_UUID.to_owned())
                    .is_none()
            );
            let fresh = &staged_versions.entries["versions"];
            assert!(!uuid::Uuid::parse_str(fresh).unwrap().is_nil());
            assert_ne!(fresh, &archive_versions.generation);
            assert!(!expected.values().any(|id| id == fresh));
            assert!(
                expected
                    .insert("versions".to_owned(), fresh.clone())
                    .is_none()
            );
            assert_eq!(staged_versions.entries, expected);
            staged_versions
                .validate_exact_inventory(&entries.keys().cloned().collect())
                .unwrap();
        } else {
            // In particular, the complete high-ratio module is still
            // checked byte-for-byte, not merely by its presence or size.
            assert_eq!(actual.data_size, expected.len() as u64, "{name}");
            assert_eq!(&actual.binary, expected, "{name}");
        }
    }
    let module = rows.iter().find(|row| row.file_name == module_key).unwrap();
    let plain = ibcmd_module_blob::unpack_plain_text_module_body(&module.binary).unwrap();
    assert_eq!(plain, text.as_bytes());
    drop(stored);
    let before = fs::read(ibcmd_filedb::data_file(&db)).unwrap();
    let backup = fs::read(ibcmd_filedb::backup_file(&db)).unwrap();
    let source = fs::read(&input).unwrap();
    // The last stream is verified after the complete high-ratio module. A
    // failure there must not replace either the live file or its prior backup.
    for trailing in [false, true] {
        let mut damaged = entries.clone();
        let version = damaged.get_mut("versions").unwrap();
        if trailing {
            version.push(0);
        } else {
            version.pop();
        }
        let document = Format15Document::new(
            metadata.storage_version(),
            damaged
                .into_iter()
                .map(|(name, bytes)| Format15Element::named(&name, Some(bytes)))
                .collect(),
        );
        let bad = dir.join(format!("damaged-{trailing}.cf"));
        let bad_bytes = write_format15_to_vec(&document).unwrap();
        fs::write(&bad, &bad_bytes).unwrap();
        let refusal = run_without_platform(&[
            "infobase".into(),
            "config".into(),
            "load".into(),
            db_path(&db),
            bad.as_os_str().to_owned(),
        ]);
        assert!(!refusal.status.success(), "{refusal:?}");
        assert!(
            String::from_utf8_lossy(&refusal.stderr).contains("element versions"),
            "{refusal:?}"
        );
        assert_eq!(fs::read(ibcmd_filedb::data_file(&db)).unwrap(), before);
        assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), backup);
        assert_eq!(fs::read(&bad).unwrap(), bad_bytes);
        assert_eq!(fs::read(&input).unwrap(), source);
    }
}

#[test]
fn a_cf_with_an_archived_deleted_row_loads_with_its_own_list() {
    // A platform's `config save` of an unapplied import writes the stage's
    // `deleted` into the file; the load replaces it by the list for this
    // infobase instead of staging two `deleted` rows (review of #494).
    use ibcmd_cf::archive::decode_packed_archive;
    use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    use std::io::Write;
    let dir = scratch("load-cf-deleted");
    let source = fixtures().join("tiny.cf");
    let file = fs::File::open(&source).unwrap();
    let limits = ResourceLimits::for_input_bytes(file.metadata().unwrap().len());
    let archive = decode_packed_archive(
        file,
        limits,
        StorageProfileId::parse("storage:test").unwrap(),
    )
    .unwrap();
    let (_, _, entries) = archive.into_parts();
    let mut entries = entries
        .into_iter()
        .map(|entry| entry.into_parts())
        .collect::<Vec<_>>();
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all("\u{feff}0".as_bytes()).unwrap();
    entries.push(("deleted".to_string(), encoder.finish().unwrap()));
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let document = Format15Document::new(
        entries.len() as u32,
        entries
            .iter()
            .map(|(name, bytes)| Format15Element::named(name, Some(bytes.clone())))
            .collect(),
    );
    let input = dir.join("archived.cf");
    fs::write(&input, write_format15_to_vec(&document).unwrap()).unwrap();
    let db = infobase(&dir, "empty");
    ok(&run(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "load".as_ref(),
        &db_path(&db),
        input.as_os_str(),
    ]));
    let out = dir.join("xml");
    ok(&export(&db, &out));
    assert_same_tree(&fixtures().join("tiny-xml"), &out, &["ConfigDumpInfo.xml"]);
}
