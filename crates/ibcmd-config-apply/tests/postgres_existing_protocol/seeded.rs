//! The actual first-publication transaction against a small PG wire peer.
use super::*;
use std::collections::BTreeSet;

#[path = "seeded_register.rs"]
mod seeded_register;

type SeedRows = Vec<(Vec<u8>, u64)>;
type ConstantRow = Vec<Vec<u8>>;
type ConstantRows = Vec<ConstantRow>;

#[derive(Clone)]
struct SeedDb {
    snapshot: ConfigurationSnapshot,
    tables: BTreeMap<String, SeedRows>,
    indexes: BTreeSet<String>,
    constants: BTreeMap<String, ConstantRows>,
    plain: BTreeSet<(String, String)>,
    clustered: BTreeSet<String>,
    registers: Option<seeded_register::RegisterModel>,
}

impl SeedDb {
    fn relations(&self) -> Vec<String> {
        RELATIONS
            .iter()
            .map(|name| (*name).to_owned())
            .chain(self.tables.keys().cloned())
            .chain(self.constants.keys().cloned())
            .chain(
                self.registers
                    .iter()
                    .flat_map(|r| r.created.keys().cloned()),
            )
            .collect()
    }

    fn namespace(&self) -> Vec<String> {
        self.relations()
            .into_iter()
            .chain(self.indexes.iter().cloned())
            .collect()
    }

    fn rows(&self, table: &str) -> &SeedRows {
        self.tables
            .get(table)
            .expect("unknown synthetic seeded relation")
    }

    fn definition(&self, table: &str) -> Value {
        if let Some(r) = self
            .registers
            .as_ref()
            .filter(|r| r.created.contains_key(table))
        {
            return r.definition(table, &self.indexes, &self.plain, &self.clustered);
        }
        if self.constants.contains_key(table) {
            let (n, i) = constant_number(table);
            let field = format!("_fld{}", n + 1);
            let ty = CONSTANT_TYPES[i].replace("public.", "");
            let plain = self.plain.contains(&(table.into(), field.clone()));
            let key_plain = self.plain.contains(&(table.into(), "_recordkey".into()));
            let ix = format!("_const{n}_1");
            assert!(self.indexes.contains(&ix));
            let columns = json!([
                {"name":field,"ty":ty,"not_null":true,"default":null,"storage":if plain {"p"}else{"x"},"plain_storage":plain,"identity":"","generated":""},
                {"name":"_recordkey","ty":"bytea","not_null":true,"default":null,"storage":if key_plain {"p"}else{"x"},"plain_storage":key_plain,"identity":"","generated":""},
            ]);
            return json!({"columns":columns,"indexes":[{"name":ix,"unique":true,"primary":false,"clustered":self.clustered.contains(&ix),"valid":true,"predicate":false,"expression":false,"columns":["_recordkey"],"definition":"synthetic singleton key"}],"constraints":[],"triggers":0,"rules":0,"foreign_keys":0,"row_security":false,"permanent":true,"extra":{"synthetic":table}});
        }
        if !self.tables.contains_key(table) {
            return super::definition(table);
        }
        let columns = [ ("_idrref", "bytea"), ("_enumorder", "numeric(10,0)") ].map(|(name,ty)| json!({"name":name,"ty":ty,"not_null":true,"default":null,"storage":"p","plain_storage":true,"identity":"","generated":""}));
        let pk = format!("{table}ng_pkey");
        let ix = format!("{table}_1");
        assert!(self.indexes.contains(&pk) && self.indexes.contains(&ix));
        json!({"columns":columns,"indexes":[
            {"name":pk,"unique":true,"primary":true,"clustered":false,"valid":true,"predicate":false,"expression":false,"columns":["_idrref"],"definition":"synthetic pk"},
            {"name":ix,"unique":true,"primary":false,"clustered":false,"valid":true,"predicate":false,"expression":false,"columns":["_enumorder","_idrref"],"definition":"synthetic unique order"}
        ],"constraints":[{"name":pk,"definition":"synthetic pk","primary":true,"not_null":false,"validated":true}],"triggers":0,"rules":0,"foreign_keys":0,"row_security":false,"permanent":true,"extra":{"synthetic":table}})
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SeedCase {
    Commit,
    Rehearse,
    WrongInsertCount,
    Missing,
    Changed,
    Extra,
    CommitRolledBack,
    ChangedConstant(usize),
    WrongKey,
}

// Native measured independent column types and scalar default cells.
const CONSTANT_TYPES: [&str; 8] = [
    "boolean",
    "public.mvarchar(10)",
    "numeric(12,2)",
    "timestamp without time zone",
    "public.mchar(5)",
    "public.mvarchar",
    "bytea",
    "bytea",
];

fn constant_number(table: &str) -> (usize, usize) {
    let n = table
        .strip_prefix("_const")
        .unwrap()
        .trim_end_matches("ng")
        .parse::<usize>()
        .unwrap();
    assert!((53..=67).contains(&n) && !n.is_multiple_of(2));
    (n, (n - 53) / 2)
}

fn constant_bind(i: usize) -> ConstantRow {
    let value = match i {
        0 => b"false".to_vec(),
        1 | 4 | 5 => vec![],
        2 => b"0".to_vec(),
        3 => b"0001-01-01T00:00:00".to_vec(),
        6 => vec![0; 16],
        7 => vec![
            1, 1, 8, 0, 0, 0, 0, 0, 0, 0, 0xef, 0xbb, 0xbf, 0x7b, 0x22, 0x55, 0x22, 0x7d,
        ],
        _ => unreachable!(),
    };
    vec![value, vec![0x31]]
}

fn constant_display(i: usize, row: &[Vec<u8>]) -> Vec<String> {
    let value = match i {
        2 => format!("{}.00", std::str::from_utf8(&row[0]).unwrap()),
        3 => format!("{}.000000 AD", std::str::from_utf8(&row[0]).unwrap()),
        4 => " ".repeat(5),
        6 | 7 => bytea(&row[0]),
        _ => std::str::from_utf8(&row[0]).unwrap().to_owned(),
    };
    vec![value, bytea(&row[1])]
}

fn constant_ddl(working: &mut SeedDb, sql: &str) -> String {
    let table = table_name(sql);
    if sql.starts_with("ALTER INDEX ") {
        let name = table.trim_end_matches("ng").to_owned();
        assert_eq!(
            sql.rsplit_once(" RENAME TO ")
                .unwrap()
                .1
                .trim_matches(['"', ';']),
            name
        );
        assert!(working.indexes.remove(table) && working.indexes.insert(name.clone()));
        assert!(working.clustered.remove(table) && working.clustered.insert(name));
        return "ALTER INDEX".into();
    }
    let (n, i) = constant_number(table);
    if sql.starts_with("CREATE TABLE ") {
        assert!(table.ends_with("ng"));
        assert!(sql.contains(&format!("\"_fld{}\" {} NOT NULL", n + 1, CONSTANT_TYPES[i])));
        assert!(sql.contains("\"_recordkey\" bytea NOT NULL") && !sql.contains("PRIMARY KEY"));
        assert!(working.constants.insert(table.into(), vec![]).is_none());
        "CREATE TABLE".into()
    } else if sql.starts_with("CREATE UNIQUE INDEX ") {
        let name = sql.split('"').nth(1).unwrap();
        assert_eq!(name, format!("_const{n}_1ng"));
        assert!(sql.contains("USING btree (\"_recordkey\")"));
        assert!(working.constants.contains_key(table) && working.indexes.insert(name.into()));
        "CREATE INDEX".into()
    } else if sql.contains(" SET STORAGE PLAIN") {
        let column = sql
            .split_once(" ALTER COLUMN ")
            .unwrap()
            .1
            .split('"')
            .nth(1)
            .unwrap();
        assert!(column == "_recordkey" || (i == 6 && column == format!("_fld{}", n + 1)));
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
        assert_eq!(index, format!("_const{n}_1ng"));
        assert!(working.indexes.contains(index) && working.clustered.insert(index.into()));
        "ALTER TABLE".into()
    } else if sql.contains(" RENAME TO ") {
        let name = table.trim_end_matches("ng");
        assert_eq!(
            sql.rsplit_once(" RENAME TO ")
                .unwrap()
                .1
                .trim_matches(['"', ';']),
            name
        );
        let rows = working.constants.remove(table).unwrap();
        assert_eq!(rows, vec![constant_bind(i)]);
        assert!(working.constants.insert(name.into(), rows).is_none());
        for column in ["_recordkey".to_owned(), format!("_fld{}", n + 1)] {
            if working.plain.remove(&(table.into(), column.clone())) {
                assert!(working.plain.insert((name.into(), column)));
            }
        }
        "ALTER TABLE".into()
    } else {
        panic!("unexpected constant DDL {sql}")
    }
}

fn expected_rows() -> SeedRows {
    [3, 1, 2]
        .into_iter()
        .enumerate()
        .map(|(ordinal, last)| {
            let mut bytes = vec![0; 16];
            bytes[6] = 0xc0;
            bytes[7] = last;
            (bytes, ordinal as u64)
        })
        .collect()
}

fn seed_ddl(working: &mut SeedDb, sql: &str) -> String {
    if working.registers.is_some() {
        return seeded_register::ddl(working, sql);
    }
    if sql.contains("public.\"_const") {
        return constant_ddl(working, sql);
    }
    if sql.starts_with("CREATE TABLE ") {
        let table = table_name(sql).to_owned();
        assert!(matches!(table.as_str(), "_enum53ng" | "_enum54ng"));
        assert!(sql.contains("\"_idrref\" bytea NOT NULL PRIMARY KEY"));
        assert!(sql.contains("\"_enumorder\" numeric(10,0) NOT NULL"));
        assert!(working.tables.insert(table.clone(), Vec::new()).is_none());
        assert!(working.indexes.insert(format!("{table}_pkey")));
        "CREATE TABLE".into()
    } else if sql.starts_with("CREATE UNIQUE INDEX ") {
        let index = sql.split('"').nth(1).unwrap().to_owned();
        let table = table_name(sql);
        assert!(working.tables.contains_key(table));
        assert!(matches!(index.as_str(), "_enum53_1ng" | "_enum54_1ng"));
        assert!(
            sql.contains("\"_enumorder\", \"_idrref\"")
                || sql.contains("\"_enumorder\",\"_idrref\"")
        );
        assert!(working.indexes.insert(index));
        "CREATE INDEX".into()
    } else if sql.starts_with("ALTER TABLE ") && sql.contains(" RENAME TO ") {
        let table = table_name(sql);
        let renamed = sql
            .rsplit_once(" RENAME TO ")
            .unwrap()
            .1
            .trim_matches(['"', ';'])
            .to_owned();
        let rows = working.tables.remove(table).unwrap();
        assert_eq!(renamed, table.trim_end_matches("ng"));
        if table == "_enum54ng" {
            assert_eq!(rows, expected_rows());
        } else {
            assert!(rows.is_empty());
        }
        assert!(working.tables.insert(renamed, rows).is_none());
        "ALTER TABLE".into()
    } else if sql.starts_with("ALTER INDEX ") && sql.contains(" RENAME TO ") {
        let old = table_name(sql);
        let new = sql
            .rsplit_once(" RENAME TO ")
            .unwrap()
            .1
            .trim_matches(['"', ';']);
        assert_eq!(new, old.trim_end_matches("ng"));
        assert!(working.indexes.remove(old) && working.indexes.insert(new.to_owned()));
        "ALTER INDEX".into()
    } else {
        panic!("unexpected seeded DDL {sql}");
    }
}

fn serve_seeded(mut socket: TcpStream, durable: &mut SeedDb, case: SeedCase) -> Vec<String> {
    socket
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    socket.set_nodelay(true).unwrap();
    body(&mut socket);
    frame(&mut socket, b'R', &[0; 4]);
    frame(&mut socket, b'Z', b"I");
    let mut working = durable.clone();
    let mut state = b'I';
    let mut log = Vec::new();
    let mut catalog_lock = false;
    while let Some((kind, message)) = receive(&mut socket) {
        if kind == b'X' {
            break;
        }
        let sql = cstring(if kind == b'P' {
            &message[1..]
        } else {
            &message
        });
        log.push(sql.to_owned());
        if kind == b'Q' {
            let tag = if sql.starts_with("BEGIN") {
                assert_eq!(state, b'I');
                working = durable.clone();
                catalog_lock = false;
                state = b'T';
                "BEGIN".into()
            } else if sql.starts_with("LOCK TABLE ONLY pg_catalog.") {
                assert_eq!(state, b'T');
                for catalog in [
                    "pg_class",
                    "pg_type",
                    "pg_event_trigger",
                    "pg_index",
                    "pg_trigger",
                ] {
                    assert!(sql.contains(&format!("pg_catalog.\"{catalog}\"")));
                }
                catalog_lock = true;
                "LOCK TABLE".into()
            } else if sql.starts_with("LOCK TABLE") {
                assert_eq!(state, b'T');
                for table in working.relations() {
                    assert!(
                        sql.contains(&format!("ONLY public.\"{table}\"")),
                        "missing lock {table}"
                    );
                }
                "LOCK TABLE".into()
            } else if sql.starts_with("SET LOCAL") {
                "SET".into()
            } else if sql.starts_with("CREATE ") || sql.starts_with("ALTER ") {
                assert_eq!(state, b'T');
                assert!(catalog_lock);
                seed_ddl(&mut working, sql)
            } else if sql.starts_with("COPY ") {
                assert_eq!(state, b'T');
                assert!(catalog_lock);
                let table = table_name(sql);
                assert!(matches!(table, "config" | "params" | "files"));
                frame(&mut socket, b'G', &[0, 0, 0]);
                let mut count = 0;
                while let Some((tag, bytes)) = receive(&mut socket) {
                    if tag == b'c' {
                        break;
                    }
                    assert_eq!(tag, b'd');
                    let new = csv_row(&bytes);
                    let rows = row_set(&mut working.snapshot, table);
                    assert!(
                        !rows
                            .iter()
                            .any(|r| r.name == new.name && r.part == new.part)
                    );
                    rows.push(new);
                    count += 1;
                }
                format!("COPY {count}")
            } else if sql == "COMMIT" {
                assert_eq!(state, b'T');
                state = b'I';
                if case == SeedCase::CommitRolledBack {
                    "ROLLBACK".into()
                } else {
                    *durable = working.clone();
                    "COMMIT".into()
                }
            } else if sql == "ROLLBACK" {
                assert_eq!(state, b'T');
                state = b'I';
                "ROLLBACK".into()
            } else {
                panic!("unexpected seeded command {sql}")
            };
            frame(&mut socket, b'C', format!("{tag}\0").as_bytes());
            frame(&mut socket, b'Z', &[state]);
            continue;
        }
        assert_eq!(kind, b'P');
        let (tag, bind) = receive(&mut socket).unwrap();
        assert_eq!(tag, b'B');
        let params = bind_params(&bind);
        for expected in b"DEH" {
            assert_eq!(receive(&mut socket).unwrap().0, *expected);
        }
        let one = |value: String| vec![vec![value]];
        if sql.starts_with("INSERT INTO public.\"_accumrgopt")
            && let Some(registers) = working.registers.as_mut()
        {
            assert_eq!(state, b'T');
            assert!(catalog_lock);
            registers.insert(sql, params);
            frame(
                &mut socket,
                b'C',
                if case == SeedCase::WrongInsertCount {
                    b"INSERT 0 2\0"
                } else {
                    b"INSERT 0 1\0"
                },
            );
        } else if sql.starts_with("INSERT INTO public.\"_const") {
            assert_eq!(state, b'T');
            assert!(catalog_lock);
            let table = table_name(sql);
            let (n, i) = constant_number(table);
            let cast = if i == 2 { "numeric" } else { CONSTANT_TYPES[i] };
            assert_eq!(
                sql,
                format!(
                    "INSERT INTO public.\"_const{n}ng\" (\"_fld{}\",\"_recordkey\") VALUES ($1::{cast},$2::bytea)",
                    n + 1
                )
            );
            assert_eq!(params, constant_bind(i));
            let target = working.constants.get_mut(table).unwrap();
            assert!(target.is_empty());
            target.push(params);
            frame(
                &mut socket,
                b'C',
                if case == SeedCase::WrongInsertCount {
                    b"INSERT 0 2\0"
                } else {
                    b"INSERT 0 1\0"
                },
            );
        } else if sql.starts_with("INSERT INTO public.\"_enum") {
            assert_eq!(state, b'T');
            assert!(catalog_lock);
            assert_eq!(
                sql,
                "INSERT INTO public.\"_enum54ng\" (\"_idrref\",\"_enumorder\") VALUES ($1::bytea,$2::numeric)"
            );
            assert_eq!(params.len(), 2);
            assert_eq!(params[0].len(), 16);
            let numeric = std::str::from_utf8(&params[1])
                .unwrap()
                .parse::<u64>()
                .unwrap();
            let rows = working.tables.get_mut("_enum54ng").unwrap();
            assert_eq!((params[0].clone(), numeric), expected_rows()[rows.len()]);
            rows.push((params[0].clone(), numeric));
            frame(
                &mut socket,
                b'C',
                if case == SeedCase::WrongInsertCount {
                    b"INSERT 0 2\0"
                } else {
                    b"INSERT 0 1\0"
                },
            );
        } else if sql.starts_with("DELETE FROM") {
            assert_eq!(state, b'T');
            let table = table_name(sql);
            let rows = row_set(&mut working.snapshot, table);
            let before = rows.len();
            if params.is_empty() {
                assert_eq!(table, "configsave");
                rows.clear();
            } else {
                let name = std::str::from_utf8(&params[0]).unwrap();
                let part =
                    u32::try_from(i32::from_be_bytes(params[1].as_slice().try_into().unwrap()))
                        .unwrap();
                rows.retain(|r| r.name != name || r.part != part);
            }
            frame(
                &mut socket,
                b'C',
                format!("DELETE {}\0", before - rows.len()).as_bytes(),
            );
        } else if sql.starts_with("UPDATE public.dbschema") {
            assert_eq!(state, b'T');
            working.snapshot.published_schema = params[0].clone();
            frame(&mut socket, b'C', b"UPDATE 1\0");
        } else if sql.starts_with("UPDATE public.schemastorage") {
            assert_eq!(state, b'T');
            let integer = |bytes: &[u8]| i64::from(i32::from_be_bytes(bytes.try_into().unwrap()));
            assert_eq!(params.len(), 5);
            let row = working
                .snapshot
                .schema_storage
                .iter_mut()
                .find(|r| r.id == integer(&params[0]))
                .unwrap();
            row.status = integer(&params[1]);
            row.current_schema = params[2].clone();
            row.new_generation_created = params[3].clone();
            row.new_generation_dropped = params[4].clone();
            frame(&mut socket, b'C', b"UPDATE 1\0");
        } else {
            let (oids, rows): (&[u32], Vec<Vec<String>>) = if sql
                .contains("current_setting('max_identifier_length')")
            {
                (&[25], one("63".into()))
            } else if sql.contains("c.oid::pg_catalog.text") {
                (
                    &[25, 25, 16],
                    working
                        .relations()
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| vec![name, (101 + i).to_string(), "t".into()])
                        .collect(),
                )
            } else if sql.contains("ORDER BY c.relname") {
                (
                    &[25],
                    working.relations().into_iter().map(|n| vec![n]).collect(),
                )
            } else if sql.contains("pg_inherits") {
                (
                    &[25, 16, 16, 16],
                    working
                        .relations()
                        .into_iter()
                        .map(|n| vec![n, "t".into(), "t".into(), "f".into()])
                        .collect(),
                )
            } else if sql.contains("json_build_object") {
                let name = table_name(std::str::from_utf8(&params[0]).unwrap());
                (&[25], one(working.definition(name).to_string()))
            } else if sql.contains("pg_catalog.starts_with(nspname::text") {
                assert_eq!(state, b'T');
                assert_eq!(
                    params,
                    vec![
                        b"ibcmd_recovery_".to_vec(),
                        b"ibcmd-postgres-retained-generation-v1:".to_vec()
                    ]
                );
                (&[25], vec![])
            } else if sql.contains("count(*) FROM pg_catalog.pg_event_trigger") {
                (&[20], one("0".into()))
            } else if sql.contains("SELECT c.relname::pg_catalog.text FROM pg_catalog.pg_class") {
                (
                    &[25],
                    working.namespace().into_iter().map(|n| vec![n]).collect(),
                )
            } else if sql.contains("SELECT t.typname::pg_catalog.text") {
                (&[25], vec![])
            } else if sql.contains("json_array_elements_text") {
                let candidates: Vec<String> = serde_json::from_slice(&params[0]).unwrap();
                (
                    &[25, 25],
                    candidates
                        .into_iter()
                        .map(|n| vec![n.clone(), format!("_{n}")])
                        .collect(),
                )
            } else if sql.contains("SELECT count(*) FROM") {
                let n = working
                    .registers
                    .as_ref()
                    .and_then(|r| {
                        sql.contains("public.\"")
                            .then(|| table_name(sql))
                            .and_then(|table| r.created.get(table))
                    })
                    .map_or(0, Vec::len);
                (&[20], one(n.to_string()))
            } else if sql.contains("FROM public.\"_accumrgopt")
                && sql.contains(" AS t ORDER BY ")
                && let Some(registers) = working.registers.as_ref()
            {
                (
                    &[17, 25, 25, 25, 25, 25, 25, 25, 25],
                    registers.readback(sql, case),
                )
            } else if sql.contains("FROM public.\"_const") && sql.contains(" AS t ORDER BY ") {
                let table = table_name(sql);
                let (_, i) = constant_number(table);
                let mut rows = working.constants[table]
                    .iter()
                    .map(|row| constant_display(i, row))
                    .collect::<Vec<_>>();
                if i == 0 {
                    match case {
                        SeedCase::Missing => rows.clear(),
                        SeedCase::Extra => rows.push(rows[0].clone()),
                        SeedCase::WrongKey => rows[0][1] = bytea(&[0x01]),
                        _ => {}
                    }
                }
                if case == SeedCase::ChangedConstant(i) {
                    rows[0][0] = match i {
                        0 => "true".into(),
                        1 | 4 | 5 => "X".into(),
                        2 => "0.01".into(),
                        3 => "0001-01-01T00:00:01.000000 AD".into(),
                        6 | 7 => bytea(&[0x55]),
                        _ => unreachable!(),
                    };
                }
                (if i >= 6 { &[17, 17] } else { &[25, 17] }, rows)
            } else if sql.contains("SELECT t.\"_idrref\"") {
                let table = table_name(sql);
                let mut rows = working.rows(table).clone();
                if table == "_enum54" {
                    match case {
                        SeedCase::Missing => {
                            rows.pop();
                        }
                        SeedCase::Changed => rows[0].1 = 90,
                        SeedCase::Extra => rows.push((vec![0x77; 16], 9)),
                        _ => {}
                    }
                }
                rows.sort();
                (
                    &[17, 25],
                    rows.into_iter()
                        .map(|(bytes, n)| vec![bytea(&bytes), n.to_string()])
                        .collect(),
                )
            } else if sql.contains("SELECT row_to_json(t)::text") {
                let table = table_name(sql);
                if table == "_MiXeDControl" {
                    (&[25], one(json!({"id":17}).to_string()))
                } else if let Some(r) = working
                    .registers
                    .as_ref()
                    .filter(|r| r.created.contains_key(table))
                {
                    (&[25], r.row_json(table))
                } else if let Some(rows) = working.constants.get(table) {
                    let (_, i) = constant_number(table);
                    (
                        &[25],
                        rows.iter()
                            .map(|row| vec![json!(constant_display(i, row)).to_string()])
                            .collect(),
                    )
                } else if working.tables.contains_key(table) {
                    (
                        &[25],
                        working
                            .rows(table)
                            .iter()
                            .map(|(bytes, n)| {
                                vec![json!({"_idrref":bytea(bytes),"_enumorder":n}).to_string()]
                            })
                            .collect(),
                    )
                } else {
                    (&[25], vec![])
                }
            } else if sql.contains("LOCALTIMESTAMP") {
                (&[25], one(PUBLISH_CLOCK.into()))
            } else if sql.contains("FROM public.dbschema") {
                (&[17], one(bytea(&working.snapshot.published_schema)))
            } else if sql.contains("FROM public.schemastorage") {
                (
                    &[23, 23, 17, 17, 17],
                    working
                        .snapshot
                        .schema_storage
                        .iter()
                        .map(|r| {
                            vec![
                                r.id.to_string(),
                                r.status.to_string(),
                                bytea(&r.current_schema),
                                bytea(&r.new_generation_created),
                                bytea(&r.new_generation_dropped),
                            ]
                        })
                        .collect(),
                )
            } else if sql.contains("octet_length(binarydata)") {
                let table = sql
                    .split_once("FROM public.")
                    .unwrap()
                    .1
                    .split_whitespace()
                    .next()
                    .unwrap();
                (
                    &[25, 23, 25, 25, 23, 20, 17, 23],
                    row_set(&mut working.snapshot, table)
                        .iter()
                        .map(row_values)
                        .collect(),
                )
            } else {
                panic!("unexpected seeded SELECT {sql}")
            };
            send_rows(&mut socket, oids, rows);
        }
        assert_eq!(receive(&mut socket).unwrap().0, b'S');
        frame(&mut socket, b'Z', &[state]);
    }
    log
}

#[test]
fn first_enumerations_are_seeded_in_generation_before_atomic_publish_and_repeat() {
    let _engine = ibcmd_cancel::engine();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for case in [
            SeedCase::Commit,
            SeedCase::Rehearse,
            SeedCase::WrongInsertCount,
            SeedCase::Missing,
            SeedCase::Changed,
            SeedCase::Extra,
            SeedCase::CommitRolledBack,
        ] {
            let (before, _) = first_source(profile, true);
            let initial = SeedDb {
                snapshot: before.clone(),
                tables: BTreeMap::new(),
                indexes: BTreeSet::new(),
                constants: BTreeMap::new(),
                plain: BTreeSet::new(),
                clustered: BTreeSet::new(),
                registers: None,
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
                std::env::temp_dir().join(format!("ibcmd-pg-enum-{}", Uuid::new_v4().simple())),
            );
            let options = Options {
                bootstrap: Some(BootstrapOptions {
                    profile,
                    ..Default::default()
                }),
                recovery_root: scratch.join("recovery"),
                rehearse: case == SeedCase::Rehearse,
            };
            let client = PgClient::new(target);
            let result = apply(&client, &options);
            let repeated = if case == SeedCase::Commit {
                let mut repeat = options.clone();
                repeat.bootstrap = None;
                Some(apply(&client, &repeat))
            } else {
                None
            };
            let (first, after, log, repeat) = worker.join().unwrap();
            assert!(
                log.iter()
                    .any(|q| q.starts_with("LOCK TABLE ONLY pg_catalog."))
            );
            if case == SeedCase::Commit {
                let report = result.unwrap();
                assert!(report.executed);
                assert_eq!(report.created_tables, 2);
                assert!(first.snapshot.staged.is_empty());
                assert_eq!(first.rows("_enum54"), &expected_rows());
                assert!(first.rows("_enum53").is_empty());
                assert_eq!(first.snapshot, after.snapshot);
                assert_eq!(first.tables, after.tables);
                for name in ["unrelated-param", "unrelated-file"] {
                    let old = before
                        .params
                        .iter()
                        .chain(&before.files)
                        .find(|r| r.name == name)
                        .unwrap();
                    assert!(
                        first
                            .snapshot
                            .params
                            .iter()
                            .chain(&first.snapshot.files)
                            .any(|r| r == old)
                    );
                }
                let artifact = report.recovery_dir.unwrap();
                let manifest: Value =
                    serde_json::from_slice(&std::fs::read(artifact.join("manifest.json")).unwrap())
                        .unwrap();
                assert_eq!(
                    manifest["format"],
                    "ibcmd-postgres-seeded-first-preimages-v1"
                );
                assert_eq!(manifest["initial_rows"].as_array().unwrap().len(), 2);
                let post: Value = serde_json::from_slice(
                    &std::fs::read(artifact.join("postimage.json")).unwrap(),
                )
                .unwrap();
                assert_eq!(post[0]["rows"], 0);
                assert_eq!(post[1]["rows"], 3);
                assert!(repeated.unwrap().unwrap().nothing_to_apply);
                assert!(repeat.iter().all(|q| !q.starts_with("CREATE")
                    && !q.starts_with("INSERT")
                    && !q.starts_with("UPDATE")
                    && !q.starts_with("COPY")));
            } else {
                if case == SeedCase::Rehearse {
                    assert!(!result.unwrap().executed);
                } else {
                    assert!(result.is_err(), "accepted {case:?}");
                }
                assert_eq!(first.snapshot, before);
                assert!(first.tables.is_empty());
                assert!(first.indexes.is_empty());
                assert_eq!(after.snapshot, before);
                if case == SeedCase::CommitRolledBack {
                    assert_eq!(log.last().unwrap(), "COMMIT");
                } else {
                    assert_eq!(log.last().unwrap(), "ROLLBACK");
                }
                if case != SeedCase::CommitRolledBack {
                    assert!(options.recovery_root.read_dir().unwrap().next().is_none());
                }
            }
        }
    }
}

#[test]
fn first_constants_are_seeded_and_verified_on_the_held_postgres_route() {
    let _engine = ibcmd_cancel::engine();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let cases = [
            SeedCase::Commit,
            SeedCase::Rehearse,
            SeedCase::WrongInsertCount,
            SeedCase::Missing,
            SeedCase::Extra,
            SeedCase::WrongKey,
            SeedCase::CommitRolledBack,
        ]
        .into_iter()
        .chain((0..CONSTANT_TYPES.len()).map(SeedCase::ChangedConstant));
        for case in cases {
            let (before, _) = first_source_with_cohort(profile, false, true, None);
            assert!(
                before
                    .staged
                    .iter()
                    .any(|r| r.name == initial_constants::owner_id(0))
            );
            let initial = SeedDb {
                snapshot: before.clone(),
                tables: BTreeMap::new(),
                indexes: BTreeSet::new(),
                constants: BTreeMap::new(),
                plain: BTreeSet::new(),
                clustered: BTreeSet::new(),
                registers: None,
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
                    .join(format!("ibcmd-pg-constants-{}", Uuid::new_v4().simple())),
            );
            let options = Options {
                bootstrap: Some(BootstrapOptions {
                    profile,
                    ..Default::default()
                }),
                recovery_root: scratch.join("recovery"),
                rehearse: case == SeedCase::Rehearse,
            };
            let client = PgClient::new(target);
            let result = apply(&client, &options);
            let repeated = if case == SeedCase::Commit {
                let mut repeat = options.clone();
                repeat.bootstrap = None;
                Some(apply(&client, &repeat))
            } else {
                None
            };
            let (first, after, log, repeat) = worker.join().unwrap();
            assert!(
                log.iter()
                    .any(|q| q.starts_with("LOCK TABLE ONLY pg_catalog."))
            );
            if case == SeedCase::Commit {
                let report = result.unwrap();
                assert!(report.executed);
                assert_eq!(report.created_tables, 8);
                assert_eq!(first.constants.len(), 8);
                assert!(first.snapshot.staged.is_empty());
                for (i, n) in (53..=67).step_by(2).enumerate() {
                    assert_eq!(
                        first.constants[&format!("_const{n}")],
                        vec![constant_bind(i)]
                    );
                }
                assert_eq!(first.constants, after.constants);
                assert_eq!(first.snapshot, after.snapshot);
                assert_eq!(first.plain, after.plain);
                assert_eq!(first.clustered, after.clustered);
                for name in ["unrelated-param", "unrelated-file"] {
                    let old = before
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
                            .any(|row| row == old)
                    );
                }
                let artifact = report.recovery_dir.unwrap();
                let manifest: Value =
                    serde_json::from_slice(&std::fs::read(artifact.join("manifest.json")).unwrap())
                        .unwrap();
                assert_eq!(manifest["initial_rows"].as_array().unwrap().len(), 8);
                let post: Value = serde_json::from_slice(
                    &std::fs::read(artifact.join("postimage.json")).unwrap(),
                )
                .unwrap();
                assert!(
                    post.as_array()
                        .unwrap()
                        .iter()
                        .all(|state| state["rows"] == 1)
                );
                assert!(repeated.unwrap().unwrap().nothing_to_apply);
                assert!(repeat.iter().all(|q| !q.starts_with("CREATE")
                    && !q.starts_with("INSERT")
                    && !q.starts_with("UPDATE")
                    && !q.starts_with("COPY")));
            } else {
                if case == SeedCase::Rehearse {
                    assert!(!result.unwrap().executed);
                } else {
                    assert!(result.is_err(), "accepted {profile:?}/{case:?}");
                }
                assert_eq!(first.snapshot, before);
                assert_eq!(after.snapshot, before);
                assert!(
                    first.constants.is_empty()
                        && first.indexes.is_empty()
                        && first.plain.is_empty()
                        && first.clustered.is_empty()
                );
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
                }
            }
        }
    }
}
