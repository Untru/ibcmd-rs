//! Exercises an exclusive File publication against a generated, populated fixture.

use std::{collections::BTreeMap, fs, path::Path};

use super::{db_path, files, fixtures, ok, run_without_platform, scratch};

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
        let backup = ibcmd_filedb::backup_file(&db);
        let prior_backup = backup.is_file().then(|| fs::read(&backup).unwrap());
        let published = apply();
        if !published.status.success() {
            assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), stage);
            assert_eq!(
                backup.is_file().then(|| fs::read(&backup).unwrap()),
                prior_backup
            );
        }
        ok(&published);
        let mut reader = FileDb::open(&db).unwrap();
        for (table, rows) in &expected {
            assert_eq!(&reader.rows(table).unwrap(), rows, "{profile}: {table}");
            reader.verify_table_indexes(table).unwrap();
        }
        let enum_table = table_name(ENUM_KIND, enum_id);
        reader.verify_table_indexes(&enum_table).unwrap();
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
