use std::collections::HashMap;

use super::model::RowMeta;
use super::objects::{AnalysisInput, analyze};
use super::si;
use super::versions::{deflate_row, inflate_row};
use crate::sql::{Dbms, ScriptVariables, SqlClient, SqlParam, SqlRow, SqlValue};

const CFG_ROOT: &str = "66193438-abc5-410b-a1f1-a204102d1a62";
const OLD_MODULE: &str = "11111111-2222-4333-8444-555555555551";
const NEW_MODULE: &str = "11111111-2222-4333-8444-555555555552";
const COMMON_MODULE_CLASS: &str = "0fe48980-252d-11d6-a3c7-0050bae0a776";
const NIL: &str = "00000000-0000-0000-0000-000000000000";
const SCAN: &str = "FROM [testdb].dbo.ConfigSave WHERE PartNo = 0 AND FileName LIKE";

#[derive(Default)]
struct Canned {
    rules: Vec<(String, Option<String>, Vec<Vec<SqlValue>>)>,
}

impl Canned {
    fn rule(&mut self, needle: &str, param: Option<&str>, rows: Vec<Vec<SqlValue>>) {
        self.rules
            .push((needle.to_owned(), param.map(str::to_owned), rows));
    }
}

impl SqlClient for Canned {
    fn dbms(&self) -> Dbms {
        Dbms::SqlServer
    }
    fn max_connections(&self) -> usize {
        1
    }
    fn run_script(&self, _script: &str, _variables: ScriptVariables) -> anyhow::Result<()> {
        unreachable!("the analysis only reads")
    }
    fn execute(&self, _statement: &str, _params: &[SqlParam<'_>]) -> anyhow::Result<u64> {
        unreachable!("the analysis only reads")
    }
    fn read_rows(
        &self,
        query: &str,
        params: &[SqlParam<'_>],
        each: &mut dyn FnMut(SqlRow) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        for (needle, param, rows) in &self.rules {
            let param_matches = match (param, params.first()) {
                (None, _) => true,
                (Some(want), Some(SqlParam::Text(got))) => want == got,
                _ => false,
            };
            if query.contains(needle.as_str()) && param_matches {
                for values in rows {
                    each(SqlRow {
                        result_set: 0,
                        values: values.clone(),
                    })?;
                }
                return Ok(());
            }
        }
        panic!("no canned answer for: {query}");
    }
    fn query_json(&self, _query: &str) -> anyhow::Result<Option<String>> {
        unreachable!()
    }
    fn write_rows(
        &self,
        _table: &str,
        _columns: &[&str],
        _rows: &[Vec<SqlParam<'_>>],
    ) -> anyhow::Result<u64> {
        unreachable!()
    }
}

fn text(value: &str) -> SqlValue {
    SqlValue::Text(value.to_owned())
}

fn blob(plain: &str) -> SqlValue {
    SqlValue::Binary(deflate_row(plain.as_bytes()).unwrap())
}

fn row(name: &str) -> RowMeta {
    RowMeta {
        name: name.to_owned(),
        part: 0,
        data_size: 1,
        byte_len: 1,
        attributes: 0,
        creation: String::new(),
        modified: String::new(),
        sha256: format!("hash of {name}"),
    }
}

fn root_descriptor(modules: &[&str], tag: &str) -> String {
    let list = if modules.is_empty() {
        format!("{{{COMMON_MODULE_CLASS},0}}")
    } else {
        format!(
            "{{{COMMON_MODULE_CLASS},{},{}}}",
            modules.len(),
            modules.join(",")
        )
    };
    format!(
        "\u{feff}{{2,{{{CFG_ROOT}}},1,{{9cd510cd-abfc-11d4-9434-004095e12fc7,{{1,{{75,\"{tag}\"}},1,{list}}}}},0}}"
    )
}

fn common_module_descriptor(uuid: &str, name: &str) -> String {
    format!(
        "\u{feff}{{1,\r\n{{12,\r\n{{3,\r\n{{1,0,{uuid}}},\"{name}\",\r\n{{1,\"en\",\"{name} synonym\"}},\"\",0,0,{NIL},0}},0,1,0,0,0,0,0}},0}}"
    )
}

fn search_information_with_common_module() -> String {
    let record = |uuid: &str, parent: &str, kind: usize, name: &str| {
        format!("{uuid},{parent},{kind},\"{name}\",\r\n{{1,1,\r\n{{\"en\",\"{name}\"}}\r\n}},0,0")
    };
    let records = [
        record(CFG_ROOT, NIL, 0, "Configuration"),
        record(OLD_MODULE, CFG_ROOT, 1, "ExistingModule"),
    ];
    format!(
        "\u{feff}{{4,\r\n{{2,cf4abeab-37b2-11d4-940f-008048da11f9,{COMMON_MODULE_CLASS}}},\r\n{{{},{}}}\r\n}}",
        records.len(),
        records.join(",")
    )
}

fn si_versions() -> String {
    "\u{feff}{0,1,\"1a621f0f-5568-4183-bd9f-f6ef670e7090.si\",11111111-1111-1111-1111-111111111111}"
        .to_owned()
}

struct Fixture {
    client: Canned,
    staged: Vec<RowMeta>,
    active: HashMap<(String, i32), RowMeta>,
}

fn common_module_fixture(
    tag_staged: &str,
    extra_bodies: &[&str],
    has_change_registrations: bool,
) -> (Fixture, bool) {
    let mut client = Canned::default();
    let db = "[testdb].dbo";
    client.rule(
        SCAN,
        None,
        vec![
            vec![
                text(CFG_ROOT),
                blob(&root_descriptor(&[OLD_MODULE, NEW_MODULE], tag_staged)),
            ],
            vec![
                text(NEW_MODULE),
                blob(&common_module_descriptor(NEW_MODULE, "AddedStubModule")),
            ],
        ],
    );
    client.rule(
        &format!("FROM {db}.Config WHERE FileName = @P1"),
        Some(CFG_ROOT),
        vec![vec![blob(&root_descriptor(&[OLD_MODULE], "v1"))]],
    );
    if has_change_registrations {
        client.rule(
            &format!("FROM {db}._ConfigChngR ORDER BY 1, 3"),
            None,
            vec![vec![SqlValue::Int(989), text("000003DD"), text("AA")]],
        );
        client.rule(
            "OBJECT_ID(N'[testdb].dbo._Node989'",
            None,
            vec![vec![SqlValue::Int(1)]],
        );
        client.rule(
            &format!("FROM {db}._Node989"),
            None,
            vec![vec![text("AA"), SqlValue::Int(0), SqlValue::Int(0)]],
        );
    }
    client.rule(
        "FileName LIKE N'%.si'",
        None,
        vec![vec![
            text("1a621f0f-5568-4183-bd9f-f6ef670e7090.si"),
            SqlValue::Int(10),
            text("ABCD"),
            blob(&search_information_with_common_module()),
        ]],
    );
    client.rule("AND PartNo <> 0", None, vec![vec![SqlValue::Int(0)]]);
    client.rule(
        "FileName = N'siVersions'",
        None,
        vec![vec![
            SqlValue::Int(5),
            text("EF01"),
            SqlValue::Binary(si_versions().into_bytes()),
        ]],
    );
    let mut names = vec![CFG_ROOT.to_owned(), NEW_MODULE.to_owned()];
    for suffix in extra_bodies {
        names.push(format!("{NEW_MODULE}.{suffix}"));
    }
    let staged: Vec<RowMeta> = names.iter().map(|name| row(name)).collect();
    let mut active = HashMap::new();
    active.insert(row(CFG_ROOT).key(), row(CFG_ROOT));
    (
        Fixture {
            client,
            staged,
            active,
        },
        has_change_registrations,
    )
}

#[test]
fn a_new_common_module_with_body_is_accepted_and_indexed_in_search_info() {
    let (fixture, has_reg) = common_module_fixture("v1", &["0"], false);
    let analysis = analyze(&AnalysisInput {
        client: &fixture.client,
        database: "testdb",
        staged: &fixture.staged,
        active: &fixture.active,
        has_change_registrations: has_reg,
    })
    .unwrap();
    assert!(analysis.blockers.is_empty(), "{:?}", analysis.blockers);
    let new = analysis.new;
    assert_eq!(new.objects.len(), 1);
    assert_eq!(new.objects[0].uuid, NEW_MODULE);
    assert_eq!(new.objects[0].kind, "CommonModule");
    assert_eq!(new.objects[0].owner, CFG_ROOT);
    assert_eq!(new.objects[0].name, "AddedStubModule");
    assert_eq!(new.objects[0].bodies, vec![format!("{NEW_MODULE}.0")]);
    assert!(new.owners.contains(CFG_ROOT));
    assert_eq!(new.kinds[NEW_MODULE], "CommonModule");
    assert!(new.rows.contains(NEW_MODULE));
    assert!(new.rows.contains(&format!("{NEW_MODULE}.0")));
    assert_eq!(new.search_info_records, 1);
    let edited = si::parse(&inflate_row(&new.search_info[0].new_bytes).unwrap()).unwrap();
    let uuids: Vec<&str> = edited.records.iter().map(|r| r.uuid.as_str()).collect();
    assert_eq!(uuids, vec![CFG_ROOT, OLD_MODULE, NEW_MODULE]);
    assert_eq!(edited.records[2].parent, CFG_ROOT);
    assert_eq!(edited.records[2].kind, 1);
    assert_eq!(edited.records[2].name, "AddedStubModule");
}

#[test]
fn a_new_common_module_without_body_is_accepted() {
    let (fixture, has_reg) = common_module_fixture("v1", &[], true);
    let analysis = analyze(&AnalysisInput {
        client: &fixture.client,
        database: "testdb",
        staged: &fixture.staged,
        active: &fixture.active,
        has_change_registrations: has_reg,
    })
    .unwrap();
    assert!(analysis.blockers.is_empty(), "{:?}", analysis.blockers);
    assert_eq!(analysis.new.objects.len(), 1);
    assert!(analysis.new.objects[0].bodies.is_empty());
    assert_eq!(analysis.new.nodes.len(), 1);
}

#[test]
fn a_new_common_module_with_unknown_body_or_root_property_edit_is_refused() {
    let (fixture_bad_body, has_reg) = common_module_fixture("v1", &["0", "1"], false);
    let analysis = analyze(&AnalysisInput {
        client: &fixture_bad_body.client,
        database: "testdb",
        staged: &fixture_bad_body.staged,
        active: &fixture_bad_body.active,
        has_change_registrations: has_reg,
    })
    .unwrap();
    assert!(
        analysis
            .blockers
            .iter()
            .any(|b| b.row == NEW_MODULE && b.reason.contains("only [\"0\"]")),
        "{:?}",
        analysis.blockers
    );

    let (fixture_bad_root, has_reg) = common_module_fixture("v2", &["0"], false);
    let analysis = analyze(&AnalysisInput {
        client: &fixture_bad_root.client,
        database: "testdb",
        staged: &fixture_bad_root.staged,
        active: &fixture_bad_root.active,
        has_change_registrations: has_reg,
    })
    .unwrap();
    assert!(
        analysis
            .blockers
            .iter()
            .any(|b| b.row == CFG_ROOT && b.reason.contains("changes more than the list")),
        "{:?}",
        analysis.blockers
    );
}
