use super::*;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, compile_descriptor, root as compiler_root,
};
use std::{fs, path::Path, sync::Arc};

type Rows = BTreeMap<String, Vec<u8>>;

// Generated independent names and flags; read only public compact XML
// scaffolds and one common-attribute/session-parameter template. No native
// input, application data, compiled CF, or external lab path.
pub(crate) fn fixture(profile: &str, dialect: &str) -> Rows {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
    let base = fixtures.join(if dialect == "2.20" {
        "file-infobase/empty-xml-8.3.27"
    } else {
        "file-infobase/empty-xml-8.5.1"
    });
    let source = fixtures.join(format!("1c-fixtures/coverage/{profile}/combined/native"));
    let common = fs::read_to_string(source.join("CommonAttributes/CovTemplate.xml")).unwrap();
    let session = fs::read_to_string(source.join("SessionParameters/CovTemplate.xml")).unwrap();
    let configuration = fs::read_to_string(base.join("Configuration.xml")).unwrap();
    let mut children = String::new();
    let mut files = vec![(
        base.join("Languages/Русский.xml"),
        Arc::new(fs::read(base.join("Languages/Русский.xml")).unwrap()),
    )];
    let mut identity = 0x1000u128;
    let mut change_id = |xml: &str, element: &str| {
        identity += 1;
        let prefix = format!("<{element} uuid=\"");
        let at = xml.find(&prefix).unwrap() + prefix.len();
        let end = at + xml[at..].find('"').unwrap();
        format!(
            "{}{}{}",
            &xml[..at],
            uuid::Uuid::from_u128(identity),
            &xml[end..]
        )
    };
    for (n, (name, sep, simultaneous)) in [
        ("ZРазделитель", true, false),
        ("Ordinary", false, false),
        ("ASeparator", true, true),
    ]
    .into_iter()
    .enumerate()
    {
        let mut xml = change_id(&common, "CommonAttribute")
            .replace("<Name>CovTemplate</Name>", &format!("<Name>{name}</Name>"));
        if sep {
            let value = format!("SeparatorValue{n}");
            let usage = format!("SeparatorUse{n}");
            xml = xml
                .replace(
                    "<DataSeparation>DontUse</DataSeparation>",
                    "<DataSeparation>Separate</DataSeparation>",
                )
                .replace(
                    "<DataSeparationValue/>",
                    &format!("<DataSeparationValue>SessionParameter.{value}</DataSeparationValue>"),
                )
                .replace(
                    "<DataSeparationUse/>",
                    &format!("<DataSeparationUse>SessionParameter.{usage}</DataSeparationUse>"),
                );
            if simultaneous {
                xml = xml.replace(
                    "<SeparatedDataUse>Independently</SeparatedDataUse>",
                    "<SeparatedDataUse>IndependentlyAndSimultaneously</SeparatedDataUse>",
                );
            }
            for (parameter, boolean) in [(value, false), (usage, true)] {
                let mut param = change_id(&session, "SessionParameter").replace(
                    "<Name>CovTemplate</Name>",
                    &format!("<Name>{parameter}</Name>"),
                );
                if boolean {
                    let start = param.find("<Type>").unwrap();
                    let end = param.find("</Type>").unwrap() + "</Type>".len();
                    param.replace_range(start..end, "<Type><v8:Type>xs:boolean</v8:Type></Type>");
                }
                children.push_str(&format!("<SessionParameter>{parameter}</SessionParameter>"));
                files.push((
                    base.join(format!("SessionParameters/{parameter}.xml")),
                    Arc::new(param.into_bytes()),
                ));
            }
        }
        children.push_str(&format!("<CommonAttribute>{name}</CommonAttribute>"));
        files.push((
            base.join(format!("CommonAttributes/{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
    let configuration =
        configuration.replace("</ChildObjects>", &format!("{children}</ChildObjects>"));
    files.push((
        base.join("Configuration.xml"),
        Arc::new(configuration.as_bytes().to_vec()),
    ));
    let context = DescriptorContext::with_files(&base, dialect, &files).unwrap();
    let facts = compiler_root::configuration_facts(configuration.as_bytes()).unwrap();
    let packed = |bytes: &[u8]| ibcmd_module_blob::deflate_raw(bytes).unwrap();
    let mut rows = BTreeMap::from([(
        service::ROOT.into(),
        packed(&compiler_root::root_row(&facts)),
    )]);
    for entry in context.index.objects.values() {
        let xml = &files
            .iter()
            .find(|(path, _)| path == &entry.path)
            .unwrap()
            .1;
        rows.insert(
            entry.uuid.clone(),
            packed(&compile_descriptor(&entry.kind, &entry.path, xml, &context).unwrap()),
        );
    }
    rows.insert(
        service::VERSION.into(),
        packed(&compiler_root::version_row(&facts).unwrap()),
    );
    let names = rows.keys().cloned().collect::<Vec<_>>();
    let mut version = 0x5000u128;
    rows.insert(
        service::VERSIONS.into(),
        packed(&compiler_root::versions_row(&names, || {
            version += 1;
            uuid::Uuid::from_u128(version).to_string()
        })),
    );
    rows
}

fn names(rows: &Rows) -> BTreeSet<String> {
    rows.keys().cloned().collect()
}

fn fetch(rows: &Rows, selected: &BTreeSet<String>) -> Rows {
    rows.iter()
        .filter(|(name, _)| selected.contains(*name))
        .map(|(name, bytes)| (name.clone(), bytes.clone()))
        .collect()
}

#[test]
fn data_separation_list_collects_declared_names_in_root_order() {
    for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
        let rows = fixture(profile, dialect);
        let mut queried = BTreeSet::new();
        let listed = collect_names(&names(&rows), |selected| {
            queried.extend(selected.iter().cloned());
            Ok(fetch(&rows, selected))
        })
        .unwrap();
        assert_eq!(listed, ["ZРазделитель", "ASeparator"]);
        assert_eq!(queried.len(), 7);
        assert!(rows.len() > queried.len());
        // Read all required metadata before any result is emitted.
        assert!(
            collect_names(&names(&rows), |selected| {
                let mut out = fetch(&rows, selected);
                if selected.contains(service::ROOT) {
                    out.remove(service::ROOT);
                }
                Ok(out)
            })
            .is_err()
        );
        let mut broken = rows.clone();
        broken.insert(
            service::VERSION.to_owned(),
            ibcmd_module_blob::deflate_raw(b"{{999,0,{80327,0}}}").unwrap(),
        );
        assert!(collect_names(&names(&broken), |selected| Ok(fetch(&broken, selected))).is_err());
        let mut broken = rows.clone();
        let mut missing = queried.clone();
        for service in [service::ROOT, service::VERSION, service::VERSIONS] {
            missing.remove(service);
        }
        // At least one declared object must remain bound to its physical row.
        broken.remove(missing.iter().next().unwrap());
        assert!(collect_names(&names(&broken), |selected| Ok(fetch(&broken, selected))).is_err());
    }
}

#[test]
fn data_separation_empty_never_fetches_any_payload() {
    assert!(
        collect_names(&BTreeSet::new(), |_| panic!(
            "empty declaration roster requested payload"
        ))
        .unwrap()
        .is_empty()
    );
}

#[test]
fn data_separation_reads_synthetic_stored_file_metadata_and_refuses_preparation() {
    use std::io::Read;
    let _engine = ibcmd_cancel::engine();
    for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
        let scratch = crate::test_scratch::TestScratch::new("separator-file");
        let path = scratch.join("1Cv8.1CD");
        let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty.1CD.gz");
        let mut plain = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(archive).unwrap())
            .read_to_end(&mut plain)
            .unwrap();
        fs::write(&path, plain).unwrap();
        let rows = fixture(profile, dialect)
            .into_iter()
            .map(|(file_name, binary)| ibcmd_filedb::ConfigRow {
                file_name,
                part_no: 0,
                data_size: binary.len() as u64,
                binary,
                creation: ibcmd_filedb::Timestamp::now_utc(),
                modified: ibcmd_filedb::Timestamp::now_utc(),
                attributes: 0,
            })
            .collect::<Vec<_>>();
        ibcmd_filedb::replace_config_table(&path, "CONFIG", &rows).unwrap();
        let sql = crate::sql::SqlExec::detached("synthetic File declaration inventory");
        let before = fs::read(&path).unwrap();
        assert_eq!(
            super::super::config_save::read_separator_list(&sql, "synthetic", Some(&path), None)
                .unwrap(),
            ["ZРазделитель", "ASeparator"]
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        let version = rows
            .iter()
            .find(|row| row.file_name == service::VERSIONS)
            .unwrap()
            .clone();
        ibcmd_filedb::replace_config_table(&path, "CONFIGSAVE", &[version]).unwrap();
        let staged = fs::read(&path).unwrap();
        assert!(
            super::super::config_save::read_separator_list(&sql, "synthetic", Some(&path), None)
                .is_err()
        );
        assert_eq!(fs::read(&path).unwrap(), staged);
    }
}
