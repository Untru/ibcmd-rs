use super::*;
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, compile_descriptor, root as compiler_root,
};
use std::{fs, io::Read, sync::Arc};

type Rows = BTreeMap<String, Vec<u8>>;

// Generated independent names and flags; read only public compact XML
// scaffolds and one common-attribute/session-parameter template. No native
// input, application data, compiled CF, or external lab path.
fn fixture(profile: &str, dialect: &str) -> Rows {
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

fn headers(rows: &Rows) -> Vec<Header> {
    rows.iter()
        .map(|(name, bytes)| Header {
            name: name.clone(),
            number: 0,
            total: bytes.len() as u64,
            attributes: 0,
        })
        .collect()
}
fn fetch(rows: &Rows, names: &BTreeSet<String>) -> Vec<(Header, Vec<u8>)> {
    headers(rows)
        .into_iter()
        .filter(|header| names.contains(&header.name))
        .map(|header| (header.clone(), rows[&header.name].clone()))
        .collect()
}
fn expected() -> Vec<String> {
    vec!["ZРазделитель".into(), "ASeparator".into()]
}

#[test]
fn data_separation_list_collects_declared_separators_in_root_order_and_reads_only_selected_rows() {
    for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
        let rows = fixture(profile, dialect);
        let mut queried = BTreeSet::new();
        let names = collect_names(headers(&rows), 0, |names| {
            queried.extend(names.iter().cloned());
            Ok(fetch(&rows, names))
        })
        .unwrap();
        assert_eq!(names, expected());
        // Root+version+versions, Configuration, all three common attributes;
        // neither Language nor SessionParameter payloads are fetched.
        assert_eq!(queried.len(), 7);
        assert!(rows.len() > queried.len());
        for (mode, pending) in [
            ("pending", 1),
            ("wrong attributes", 0),
            ("missing part", 0),
            ("corrupt payload", 0),
        ] {
            assert!(
                collect_names(headers(&rows), pending, |names| {
                    let mut result = fetch(&rows, names);
                    if names.len() == 3 && names.contains(service::ROOT) {
                        match mode {
                            "wrong attributes" => result[0].0.attributes = 1,
                            "missing part" => {
                                result.pop();
                            }
                            "corrupt payload" => {
                                result[0].1.pop();
                            }
                            _ => {}
                        }
                    }
                    Ok(result)
                })
                .is_err(),
                "{mode} {profile}"
            );
        }
    }
    assert!(
        collect_names(Vec::new(), 0, |_| panic!("empty must not fetch payload"))
            .unwrap()
            .is_empty()
    );
    assert!(collect_names(Vec::new(), 1, |_| panic!("prepared must not fetch payload")).is_err());
    assert!(selector(&BTreeSet::from(["'unsafe".into()])).is_err());
}

#[test]
fn data_separation_list_rejects_unknown_enum_and_duplicate_descriptor_identity() {
    let mut rows = fixture("8.3.27.2214", "2.20");
    let header = parse_root_plain(&inflate(&rows[service::ROOT]).unwrap()).unwrap();
    let graph = descriptor(&rows, &header.configuration_uuid).unwrap();
    let members = root::configuration_service_facts(&graph)
        .unwrap()
        .children
        .into_iter()
        .find(|(kind, _)| kind == "CommonAttribute")
        .unwrap()
        .1;
    let mut row = descriptor(&rows, &members[0]).unwrap();
    row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[5] = Brace::num(2);
    let original = rows
        .insert(
            members[0].clone(),
            ibcmd_module_blob::deflate_raw(&ibcmd_restructure::brace::serialize_row(&row)).unwrap(),
        )
        .unwrap();
    assert!(collect_names(headers(&rows), 0, |names| Ok(fetch(&rows, names))).is_err());
    rows.insert(members[0].clone(), original);
    rows.insert(members[1].clone(), rows[&members[0]].clone());
    assert!(collect_names(headers(&rows), 0, |names| Ok(fetch(&rows, names))).is_err());
}

#[test]
fn data_separation_list_rejects_a_valid_but_stale_configuration_version() {
    let old = fixture("8.3.27.2214", "2.20");
    let mut current = fixture("8.5.1.1529", "2.21");
    let current_version = current[service::VERSION].clone();
    let current_root = parse_root_plain(&inflate(&current[service::ROOT]).unwrap()).unwrap();
    let root_facts = root::configuration_service_facts(
        &descriptor(&current, &current_root.configuration_uuid).unwrap(),
    )
    .unwrap();
    assert_eq!(root_facts.compatibility, 80501);
    let stale = old[service::VERSION].clone();
    assert!(
        ibcmd_restructure::configuration_service::parse_version_plain(&inflate(&stale).unwrap())
            .is_ok()
    );
    current.insert(service::VERSION.into(), stale);
    assert!(collect_names(headers(&current), 0, |names| Ok(fetch(&current, names))).is_err());
    current.insert(service::VERSION.into(), current_version);
    assert_eq!(
        collect_names(headers(&current), 0, |names| Ok(fetch(&current, names))).unwrap(),
        expected()
    );
}

#[test]
fn data_separation_list_rejects_unclassified_attribute_identity_and_body_shapes() {
    for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
        let rows = fixture(profile, dialect);
        let root_id = parse_root_plain(&inflate(&rows[service::ROOT]).unwrap()).unwrap();
        let members = root::configuration_service_facts(
            &descriptor(&rows, &root_id.configuration_uuid).unwrap(),
        )
        .unwrap()
        .children
        .into_iter()
        .find(|(kind, _)| kind == "CommonAttribute")
        .unwrap()
        .1;
        for mutation in [
            "truncated-body",
            "wrapper-width",
            "wrapper-tag",
            "identity-width",
            "identity-tag",
            "identity-variant",
        ] {
            let mut corrupted = rows.clone();
            let mut row = descriptor(&rows, &members[0]).unwrap();
            let body = row.as_list_mut().unwrap()[1].as_list_mut().unwrap()[1]
                .as_list_mut()
                .unwrap();
            if mutation == "truncated-body" {
                body.pop();
            } else {
                let typed = body[1].as_list_mut().unwrap();
                match mutation {
                    "wrapper-width" => {
                        typed.pop();
                    }
                    "wrapper-tag" => typed[0] = Brace::num(3),
                    _ => {
                        let header = typed[1].as_list_mut().unwrap();
                        let identity = header[1].as_list_mut().unwrap();
                        match mutation {
                            "identity-width" => identity.push(Brace::num(0)),
                            "identity-tag" => identity[0] = Brace::num(2),
                            "identity-variant" => identity[1] = Brace::num(1),
                            _ => unreachable!(),
                        }
                    }
                }
            }
            corrupted.insert(
                members[0].clone(),
                ibcmd_module_blob::deflate_raw(&ibcmd_restructure::brace::serialize_row(&row))
                    .unwrap(),
            );
            assert!(
                collect_names(headers(&corrupted), 0, |names| Ok(fetch(&corrupted, names)))
                    .is_err(),
                "{profile}/{mutation}"
            );
        }
    }
}

#[test]
fn data_separation_list_file_selects_only_metadata_and_preserves_the_disposable_file() {
    for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
        let scratch = crate::test_scratch::TestScratch::new("separator-metadata-file");
        let path = scratch.join("1Cv8.1CD");
        let fixture_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/file-infobase/empty.1CD.gz");
        let mut binary = Vec::new();
        flate2::read::GzDecoder::new(fs::File::open(fixture_path).unwrap())
            .read_to_end(&mut binary)
            .unwrap();
        fs::write(&path, binary).unwrap();
        let rows = fixture(profile, dialect);
        // Pure metadata test setup, not a schema-apply claim: put a
        // generated descriptor graph into an owned empty file.
        let records = rows
            .into_iter()
            .map(|(name, binary)| ibcmd_filedb::ConfigRow {
                file_name: name,
                part_no: 0,
                attributes: 0,
                data_size: binary.len() as u64,
                binary,
                creation: ibcmd_filedb::Timestamp([0; 7]),
                modified: ibcmd_filedb::Timestamp([0; 7]),
            })
            .collect::<Vec<_>>();
        ibcmd_filedb::replace_config_table(&path, "CONFIG", &records).unwrap();
        let before = fs::read(&path).unwrap();
        assert_eq!(file(&path).unwrap(), expected());
        assert_eq!(fs::read(&path).unwrap(), before);
    }
}

fn selector_names(query: &str) -> BTreeSet<String> {
    query
        .split_once(" IN (")
        .unwrap()
        .1
        .strip_suffix(')')
        .unwrap()
        .split(',')
        .map(|x| {
            x.strip_prefix('\'')
                .unwrap()
                .strip_suffix('\'')
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Scenario {
    Valid,
    Prepared,
    Filtered,
    WrongColumn,
    CorruptPart,
}

fn wire_tag(stream: &mut std::net::TcpStream, tag: u8, body: &[u8]) {
    use std::io::Write;
    stream.write_all(&[tag]).unwrap();
    stream
        .write_all(&((body.len() + 4) as u32).to_be_bytes())
        .unwrap();
    stream.write_all(body).unwrap();
}
fn wire_row(stream: &mut std::net::TcpStream, values: &[&str]) {
    let mut body = (values.len() as u16).to_be_bytes().to_vec();
    for value in values {
        body.extend_from_slice(&(value.len() as u32).to_be_bytes());
        body.extend_from_slice(value.as_bytes());
    }
    wire_tag(stream, b'D', &body);
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn mock_pg(
    listener: std::net::TcpListener,
    rows: Rows,
    scenario: Scenario,
) -> (Vec<String>, BTreeSet<String>) {
    listener.set_nonblocking(true).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(5))
            }
            Err(e) => panic!("separator wire accept: {e}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(10)))
        .unwrap();
    let mut start = [0; 4];
    stream.read_exact(&mut start).unwrap();
    let mut startup = vec![0; u32::from_be_bytes(start) as usize - 4];
    stream.read_exact(&mut startup).unwrap();
    wire_tag(&mut stream, b'R', &0u32.to_be_bytes());
    wire_tag(&mut stream, b'Z', b"I");
    let mut queries = Vec::new();
    let mut selected = BTreeSet::new();
    loop {
        let mut head = [0; 5];
        match stream.read_exact(&mut head) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => panic!("separator wire read: {e}"),
        };
        let mut body = vec![0; u32::from_be_bytes(head[1..].try_into().unwrap()) as usize - 4];
        stream.read_exact(&mut body).unwrap();
        if head[0] == b'X' {
            break;
        }
        assert_eq!(head[0], b'Q');
        let query = String::from_utf8(body[..body.len() - 1].to_vec()).unwrap();
        let tag = if query=="BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY" {"BEGIN"}
        else if query=="SET LOCAL search_path=pg_catalog,public" {"SET"}
        else if query=="LOCK TABLE ONLY public.config, ONLY public.configsave IN ACCESS SHARE MODE NOWAIT" {"LOCK TABLE"}
        else if query.starts_with("SELECT (count(*)=2 AND NOT EXISTS") { wire_row(&mut stream,&[if scenario==Scenario::Filtered {"0"} else {"1"}]); "SELECT 1" }
        else if query.starts_with("SELECT c.relname::text,a.attnum") {
            for table in ["config","configsave"] { for (n,(name,ns,ty,width)) in Layout::POSTGRES_STORAGE_COLUMNS.iter().enumerate() {
                wire_row(&mut stream,&[table,&(n+1).to_string(),name,ns,ty,&width.to_string(),if scenario==Scenario::WrongColumn && *name=="binarydata" {"0"} else {"1"}]);
            }} "SELECT 14"
        } else if query=="SELECT count(*) FROM ONLY public.configsave" {wire_row(&mut stream,&[if scenario==Scenario::Prepared {"1"} else {"0"}]); "SELECT 1"}
        else if query=="SELECT filename::text,partno,datasize,attributes FROM ONLY public.config" {
            for header in headers(&rows){wire_row(&mut stream,&[&header.name,"0",&header.total.to_string(),"0"]);} "SELECT 1"
        } else if query.starts_with("SELECT filename::text,partno,datasize,attributes,encode(binarydata,'hex') FROM ONLY public.config WHERE") {
            let names=selector_names(&query); selected.extend(names.iter().cloned());
            for (header,mut bytes) in fetch(&rows,&names){if scenario==Scenario::CorruptPart {bytes.pop();} wire_row(&mut stream,&[&header.name,"0",&header.total.to_string(),"0",&hex(&bytes)]);} "SELECT 1"
        } else if query=="COMMIT" {"COMMIT"} else if query=="ROLLBACK" {"ROLLBACK"} else {panic!("unadmitted separator query: {query}")};
        let mut complete = tag.as_bytes().to_vec();
        complete.push(0);
        wire_tag(&mut stream, b'C', &complete);
        wire_tag(
            &mut stream,
            b'Z',
            if matches!(tag, "COMMIT" | "ROLLBACK") {
                b"I"
            } else {
                b"T"
            },
        );
        queries.push(query);
    }
    (queries, selected)
}

#[test]
fn data_separation_list_postgres_wire_is_protected_selective_and_read_only() {
    for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
        let rows = fixture(profile, dialect);
        for scenario in [
            Scenario::Valid,
            Scenario::Prepared,
            Scenario::Filtered,
            Scenario::WrongColumn,
            Scenario::CorruptPart,
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let endpoint = listener.local_addr().unwrap().to_string();
            let source = rows.clone();
            let worker = std::thread::spawn(move || mock_pg(listener, source, scenario));
            let target = PgTarget::new(&endpoint, "synthetic", Some("synthetic"), None).unwrap();
            let result = pg(&target);
            let (queries, selected) = worker.join().unwrap();
            assert_eq!(
                result.is_ok(),
                scenario == Scenario::Valid,
                "{profile}/{scenario:?}: {result:?}"
            );
            assert_eq!(
                queries[0],
                "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY"
            );
            assert!(queries[2].contains("ACCESS SHARE MODE NOWAIT"));
            assert!(queries.iter().all(|query| !query.contains("row_security=")
                && !query.starts_with("UPDATE")
                && !query.starts_with("INSERT")
                && !query.starts_with("DELETE")));
            if scenario == Scenario::Valid {
                assert_eq!(result.unwrap(), expected());
                assert_eq!(queries.last().unwrap(), "COMMIT");
                assert_eq!(selected.len(), 7);
            } else {
                assert_eq!(queries.last().unwrap(), "ROLLBACK");
                if scenario != Scenario::CorruptPart {
                    assert!(selected.is_empty());
                }
            }
        }
    }
}

struct MockMs {
    rows: Rows,
    scenario: Scenario,
    selected: BTreeSet<String>,
}
impl SqlSession for MockMs {
    fn read_rows(
        &mut self,
        query: &str,
        params: &[crate::sql::SqlParam<'_>],
        each: &mut dyn FnMut(crate::sql::SqlRow) -> Result<()>,
    ) -> Result<()> {
        use crate::sql::SqlValue as V;
        assert!(params.is_empty());
        let text = |s: &str| V::Text(s.into());
        let mut emit = |values| {
            each(crate::sql::SqlRow {
                result_set: 0,
                values,
            })
        };
        if query.starts_with("SELECT t.name,c.column_id") {
            for table in ["Config", "ConfigSave"] {
                for (n, (name, ty, width, precision, scale)) in
                    Layout::MSSQL_STORAGE_COLUMNS.iter().enumerate()
                {
                    emit(vec![
                        text(table),
                        V::Int((n + 1) as i64),
                        text(name),
                        text(ty),
                        V::Int(*width),
                        V::Int(*precision),
                        V::Int(*scale),
                        V::Int(
                            if self.scenario == Scenario::WrongColumn && *name == "BinaryData" {
                                0
                            } else {
                                1
                            },
                        ),
                    ])?;
                }
            }
        } else if query == "SELECT COUNT_BIG(*) FROM dbo.ConfigSave" {
            emit(vec![V::Int(i64::from(self.scenario == Scenario::Prepared))])?;
        } else if query.starts_with("SELECT CONVERT(nvarchar(max),FileName)") {
            let selected = query.contains(" WHERE ");
            let names = if selected {
                selector_names(query)
            } else {
                self.rows.keys().cloned().collect()
            };
            for (header, mut bytes) in fetch(&self.rows, &names) {
                let mut values = vec![
                    text(&header.name),
                    V::Int(0),
                    V::Int(header.total as i64),
                    V::Int(0),
                ];
                if selected {
                    self.selected.insert(header.name.clone());
                    if self.scenario == Scenario::CorruptPart {
                        bytes.pop();
                    }
                    values.push(V::Binary(bytes));
                }
                emit(values)?;
            }
        } else {
            panic!("unadmitted SQL Server separator query: {query}");
        }
        Ok(())
    }
}

#[test]
fn data_separation_list_mssql_held_reader_only_selects_declared_metadata() {
    let work = ms_work("synthetic").unwrap();
    assert!(
        work.contains("BEGIN TRANSACTION")
            && work.contains("TABLOCK,HOLDLOCK")
            && work.contains("VIEW DEFINITION")
            && work.contains("VIEW SECURITY DEFINITION")
            && work.contains("sys.security_policies")
    );
    for (profile, dialect) in [("8.3.27.2214", "2.20"), ("8.5.1.1529", "2.21")] {
        let rows = fixture(profile, dialect);
        for scenario in [
            Scenario::Valid,
            Scenario::Prepared,
            Scenario::WrongColumn,
            Scenario::CorruptPart,
        ] {
            let mut session = MockMs {
                rows: rows.clone(),
                scenario,
                selected: BTreeSet::new(),
            };
            let result = ms_read(&mut session);
            assert_eq!(
                result.is_ok(),
                scenario == Scenario::Valid,
                "{profile}/{scenario:?}: {result:?}"
            );
            assert_eq!(session.rows, rows);
            if scenario == Scenario::Valid {
                assert_eq!(result.unwrap(), expected());
                assert_eq!(session.selected.len(), 7);
            } else if scenario != Scenario::CorruptPart {
                assert!(session.selected.is_empty());
            }
        }
    }
}
