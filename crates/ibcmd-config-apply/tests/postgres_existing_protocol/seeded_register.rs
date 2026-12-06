//! Own first-publication PostgreSQL wire peer for a measured split register.
//! This models expected statements and typed records, not a real SQL server.
use super::*;
use ibcmd_config_apply::portable::PublicationPlan;
use ibcmd_restructure::{
    postgres::Renderer,
    schema::{PhysicalTable, SqlType},
};

type Row = Vec<Vec<u8>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RegisterModel {
    definitions: BTreeMap<String, PhysicalTable>,
    remaining_ddl: BTreeSet<String>,
    pub(super) created: BTreeMap<String, Vec<Row>>,
    seed_table: String,
    seed: Row,
}

impl RegisterModel {
    fn new(plan: &PublicationPlan, owner: Uuid) -> Self {
        let renderer = Renderer::new(63).unwrap();
        let [seed] = plan.initial_rows() else {
            panic!("expected exactly one measured split option seed")
        };
        let definitions = plan
            .created_tables()
            .iter()
            .map(|table| (table.name.to_ascii_lowercase(), table.clone()))
            .collect();
        let remaining_ddl = plan
            .created_tables()
            .iter()
            .flat_map(|table| {
                renderer
                    .create_table(table, "NG")
                    .unwrap()
                    .into_iter()
                    .chain(renderer.publish_generation(table, "NG").unwrap())
            })
            .collect();
        Self {
            definitions,
            remaining_ddl,
            created: BTreeMap::new(),
            seed_table: seed.table().to_ascii_lowercase(),
            seed: vec![
                owner.to_bytes_le().to_vec(),
                b"0001-01-01T00:00:00".to_vec(),
                b"true".to_vec(),
                b"9".to_vec(),
                b"1".to_vec(),
                b"0".to_vec(),
                b"3999-11-01T00:00:00".to_vec(),
                b"true".to_vec(),
                b"0001-01-01T00:00:00".to_vec(),
            ],
        }
    }

    pub(super) fn definition(
        &self,
        name: &str,
        indexes: &BTreeSet<String>,
        plain: &BTreeSet<(String, String)>,
        clustered: &BTreeSet<String>,
    ) -> Value {
        let table = &self.definitions[name];
        let renderer = Renderer::new(63).unwrap();
        let columns=table.columns.iter().map(|column| {
            let col=column.name.to_ascii_lowercase();
            let plain=plain.contains(&(name.into(),col.clone()));
            let ty=renderer.column_type(column).unwrap().replace("public.","");
            json!({"name":col,"ty":ty,"not_null":!column.nullable,"default":if column.sql_type==SqlType::Timestamp {Some("0")}else{None},
              "storage":if plain{"p"}else{"x"},"plain_storage":plain,"identity":"","generated":""})
        }).collect::<Vec<_>>();
        let mut keys = Vec::new();
        let mut constraints = Vec::new();
        if let Some(primary) = &table.inline_pk {
            let pk = format!("{name}ng_pkey");
            assert!(indexes.contains(&pk));
            keys.push(json!({"name":pk,"unique":true,"primary":true,"clustered":false,"valid":true,"predicate":false,"expression":false,"columns":[primary.to_ascii_lowercase()],"definition":"synthetic primary"}));
            constraints.push(json!({"name":pk,"definition":"synthetic primary","primary":true,"not_null":false,"validated":true}));
        }
        for index in &table.indexes {
            let index_name = index.name.to_ascii_lowercase();
            assert!(indexes.contains(&index_name));
            keys.push(json!({"name":index_name,"unique":index.unique,"primary":false,"clustered":clustered.contains(&index_name),"valid":true,"predicate":false,"expression":false,"columns":index.columns.iter().map(|col|col.to_ascii_lowercase()).collect::<Vec<_>>(),"definition":"synthetic declared index"}));
        }
        json!({"columns":columns,"indexes":keys,"constraints":constraints,"triggers":0,"rules":0,"foreign_keys":0,"row_security":false,"permanent":true,"extra":{"synthetic":name}})
    }

    pub(super) fn insert(&mut self, sql: &str, params: Row) {
        let table = table_name(sql);
        assert_eq!(table, format!("{}ng", self.seed_table));
        assert_eq!(
            sql,
            format!(
                "INSERT INTO public.\"{table}\" (\"_regid\",\"_period\",\"_actualperiod\",\"_periodicity\",\"_repetitionfactor\",\"_usetotals\",\"_minperiod\",\"_usesplitter\",\"_mincalculatedperiod\") VALUES ($1::bytea,$2::timestamp without time zone,$3::boolean,$4::numeric,$5::numeric,$6::numeric,$7::timestamp without time zone,$8::boolean,$9::timestamp without time zone)"
            )
        );
        assert_eq!(params, self.seed);
        let rows = self.created.get_mut(table).unwrap();
        assert!(rows.is_empty());
        rows.push(params);
    }

    fn display(row: &Row) -> Vec<String> {
        row.iter()
            .enumerate()
            .map(|(index, bytes)| {
                if index == 0 {
                    return bytea(bytes);
                }
                let text = std::str::from_utf8(bytes).unwrap();
                if matches!(index, 1 | 6 | 8) {
                    format!("{text}.000000 AD")
                } else {
                    text.to_owned()
                }
            })
            .collect()
    }

    pub(super) fn readback(&self, sql: &str, case: SeedCase) -> Vec<Vec<String>> {
        let table = table_name(sql);
        assert_eq!(table, self.seed_table);
        let mut rows = self.created[table]
            .iter()
            .map(Self::display)
            .collect::<Vec<_>>();
        match case {
            SeedCase::Changed => rows[0][6] = "3999-11-02T00:00:00.000000 AD".into(),
            SeedCase::Missing => rows.clear(),
            SeedCase::Extra => rows.push(rows[0].clone()),
            _ => {}
        }
        rows
    }

    pub(super) fn row_json(&self, table: &str) -> Vec<Vec<String>> {
        self.created[table]
            .iter()
            .map(|r| vec![json!(Self::display(r)).to_string()])
            .collect()
    }
}

pub(super) fn ddl(working: &mut SeedDb, sql: &str) -> String {
    let model = working.registers.as_mut().unwrap();
    assert!(
        model.remaining_ddl.remove(sql),
        "unexpected or duplicate typed DDL {sql}"
    );
    let table = table_name(sql);
    if sql.starts_with("CREATE TABLE ") {
        let name = table.strip_suffix("ng").unwrap();
        if model.definitions[name].inline_pk.is_some() {
            assert!(working.indexes.insert(format!("{table}_pkey")));
        }
        assert!(model.created.insert(table.into(), vec![]).is_none());
        "CREATE TABLE".into()
    } else if sql.starts_with("CREATE INDEX ") || sql.starts_with("CREATE UNIQUE INDEX ") {
        assert!(model.created.contains_key(table));
        assert!(
            working
                .indexes
                .insert(sql.split('"').nth(1).unwrap().into())
        );
        "CREATE INDEX".into()
    } else if sql.contains(" SET STORAGE PLAIN") {
        let column = sql
            .split_once(" ALTER COLUMN ")
            .unwrap()
            .1
            .split('"')
            .nth(1)
            .unwrap();
        assert!(working.plain.insert((table.into(), column.into())));
        "ALTER TABLE".into()
    } else if sql.contains(" CLUSTER ON ") {
        let index = sql
            .split_once(" CLUSTER ON ")
            .unwrap()
            .1
            .split('"')
            .nth(1)
            .unwrap();
        assert!(working.indexes.contains(index) && working.clustered.insert(index.into()));
        "ALTER TABLE".into()
    } else if sql.starts_with("ALTER TABLE ") && sql.contains(" RENAME TO ") {
        let name = table.strip_suffix("ng").unwrap();
        let rows = model.created.remove(table).unwrap();
        assert!(model.created.insert(name.into(), rows).is_none());
        for column in &model.definitions[name].columns {
            let col = column.name.to_ascii_lowercase();
            if working.plain.remove(&(table.into(), col.clone())) {
                assert!(working.plain.insert((name.into(), col)));
            }
        }
        "ALTER TABLE".into()
    } else if sql.starts_with("ALTER INDEX ") && sql.contains(" RENAME TO ") {
        let name = table.strip_suffix("ng").unwrap();
        assert!(working.indexes.remove(table) && working.indexes.insert(name.into()));
        if working.clustered.remove(table) {
            assert!(working.clustered.insert(name.into()));
        }
        "ALTER INDEX".into()
    } else {
        panic!("unexpected typed DDL {sql}")
    }
}

#[test]
fn first_accumulation_split_seed_is_verified_inside_held_postgres_transaction() {
    use accumulation_register_source::{CONTROL_CASES, Case, SPLIT};
    use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
    let _engine = ibcmd_cancel::engine();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let platform = if profile == BootstrapProfile::Platform85 {
            "8.5.1.1529"
        } else {
            "8.3.27.2214"
        };
        let xml=std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/AccumulationRegisters/{SPLIT}.xml"))).unwrap();
        let doc = MetadataXml::parse(&xml).unwrap();
        let owner = Uuid::parse_str(doc.object().unwrap().attr("uuid").unwrap()).unwrap();
        let mode = CONTROL_CASES
            .iter()
            .copied()
            .find(|c| *c == Case::SplitMembers)
            .unwrap();
        for case in [
            SeedCase::Commit,
            SeedCase::Rehearse,
            SeedCase::WrongInsertCount,
            SeedCase::Changed,
            SeedCase::Missing,
            SeedCase::Extra,
            SeedCase::CommitRolledBack,
        ] {
            let (before, _) = first_source_with_cohort(profile, false, false, Some(mode));
            let bootstrap = BootstrapOptions {
                profile,
                ..Default::default()
            };
            let plan = plan_first(
                &before,
                &bootstrap,
                &StoredTimestamp::PostgreSql(PUBLISH_CLOCK.into()),
            )
            .unwrap();
            let model = RegisterModel::new(&plan, owner);
            let initial = SeedDb {
                snapshot: before.clone(),
                tables: BTreeMap::new(),
                indexes: BTreeSet::new(),
                constants: BTreeMap::new(),
                plain: BTreeSet::new(),
                clustered: BTreeSet::new(),
                registers: Some(model.clone()),
            };
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let target = PgTarget::new(
                &listener.local_addr().unwrap().to_string(),
                "synthetic",
                None,
                None,
            )
            .unwrap();
            let worker = std::thread::spawn(move || {
                let mut durable = initial;
                let log = serve_seeded(listener.accept().unwrap().0, &mut durable, case);
                let first = durable.clone();
                let repeat = if case == SeedCase::Commit {
                    serve_seeded(listener.accept().unwrap().0, &mut durable, SeedCase::Commit)
                } else {
                    vec![]
                };
                (first, durable, log, repeat)
            });
            let scratch = test_scratch::TestScratch::adopt(
                std::env::temp_dir()
                    .join(format!("ibcmd-pg-accumulation-{}", Uuid::new_v4().simple())),
            );
            let options = Options {
                bootstrap: Some(bootstrap),
                recovery_root: scratch.join("recovery"),
                rehearse: case == SeedCase::Rehearse,
            };
            let client = PgClient::new(target);
            let result = apply(&client, &options);
            let repeat = if case == SeedCase::Commit {
                let mut repeat = options.clone();
                repeat.bootstrap = None;
                Some(apply(&client, &repeat))
            } else {
                None
            };
            let (first, after, log, repeat_log) = worker.join().unwrap();
            assert!(
                log.iter()
                    .any(|query| query.starts_with("LOCK TABLE ONLY pg_catalog."))
            );
            let first_registers = first.registers.unwrap();
            if case == SeedCase::Commit {
                let report = result.unwrap();
                assert!(report.executed && first.snapshot.staged.is_empty());
                assert_eq!(
                    first_registers.created[&model.seed_table],
                    vec![model.seed.clone()]
                );
                assert!(first_registers.remaining_ddl.is_empty());
                assert_eq!(first_registers.created.len(), plan.created_tables().len());
                assert_eq!(first_registers, after.registers.unwrap());
                assert_eq!(first.snapshot, after.snapshot);
                for name in ["unrelated-param", "unrelated-file"] {
                    let retained = before
                        .params
                        .iter()
                        .chain(&before.files)
                        .find(|row| row.name == name)
                        .unwrap();
                    assert!(
                        first
                            .snapshot
                            .params
                            .iter()
                            .chain(&first.snapshot.files)
                            .any(|row| row == retained)
                    );
                }
                let artifact = report.recovery_dir.unwrap();
                let manifest: Value =
                    serde_json::from_slice(&std::fs::read(artifact.join("manifest.json")).unwrap())
                        .unwrap();
                assert_eq!(
                    manifest["initial_rows"],
                    serde_json::to_value(plan.initial_rows()).unwrap()
                );
                let post: Value = serde_json::from_slice(
                    &std::fs::read(artifact.join("postimage.json")).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    post.as_array()
                        .unwrap()
                        .iter()
                        .map(|s| s["rows"].as_u64().unwrap())
                        .sum::<u64>(),
                    1
                );
                assert!(repeat.unwrap().unwrap().nothing_to_apply);
                assert!(repeat_log.iter().all(|q| !q.starts_with("CREATE")
                    && !q.starts_with("INSERT")
                    && !q.starts_with("UPDATE")
                    && !q.starts_with("COPY")));
            } else {
                if case == SeedCase::Rehearse {
                    assert!(!result.unwrap().executed)
                } else {
                    assert!(result.is_err(), "accepted {case:?}")
                };
                assert_eq!(first.snapshot, before);
                assert!(first_registers.created.is_empty() && first.indexes.is_empty());
                assert_eq!(after.snapshot, before);
                assert_eq!(
                    log.last().unwrap(),
                    if case == SeedCase::CommitRolledBack {
                        "COMMIT"
                    } else {
                        "ROLLBACK"
                    }
                );
                if case != SeedCase::CommitRolledBack {
                    assert!(options.recovery_root.read_dir().unwrap().next().is_none());
                } else {
                    let artifacts = options
                        .recovery_root
                        .read_dir()
                        .unwrap()
                        .collect::<Result<Vec<_>, _>>()
                        .unwrap();
                    let [artifact] = artifacts.as_slice() else {
                        panic!("one retained attempted-publication receipt")
                    };
                    let manifest: Value = serde_json::from_slice(
                        &std::fs::read(artifact.path().join("manifest.json")).unwrap(),
                    )
                    .unwrap();
                    assert_eq!(
                        manifest["initial_rows"],
                        serde_json::to_value(plan.initial_rows()).unwrap()
                    );
                    assert!(artifact.path().join("postimage.json").is_file());
                }
            }
        }
    }
}
