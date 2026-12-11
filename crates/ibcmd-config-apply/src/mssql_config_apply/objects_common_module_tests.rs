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

const ROLE_CLASS: &str = "09736b02-9cac-4e3f-b4f7-d3e9576ab948";
const EVENT_SUB_CLASS: &str = "4e828da6-0f44-4b5b-b1c0-a2b3cfe7bdcc";
const HTTP_SVC_CLASS: &str = "0fffc09c-8f4c-47cc-b41c-8d5c5a221d79";
const CATALOG_CLASS: &str = "cf4abea6-37b2-11d4-940f-008048da11f9";

const OLD_ROLE: &str = "22222222-2222-4333-8444-555555555551";
const NEW_ROLE: &str = "22222222-2222-4333-8444-555555555552";
const OLD_EVENT_SUB: &str = "33333333-2222-4333-8444-555555555551";
const NEW_EVENT_SUB: &str = "33333333-2222-4333-8444-555555555552";
const OLD_HTTP_SVC: &str = "44444444-2222-4333-8444-555555555551";
const NEW_HTTP_SVC: &str = "44444444-2222-4333-8444-555555555552";
const NESTED_URL_TPL: &str = "44444444-2222-4333-8444-555555555553";
const OLD_CATALOG: &str = "55555555-2222-4333-8444-555555555551";
const NEW_CATALOG: &str = "55555555-2222-4333-8444-555555555552";

fn multi_kind_root_descriptor(
    roles: &[&str],
    event_subs: &[&str],
    http_svcs: &[&str],
    catalogs: &[&str],
) -> String {
    let slot = |class: &str, ids: &[&str]| {
        if ids.is_empty() {
            format!("{{{class},0}}")
        } else {
            format!("{{{class},{},{}}}", ids.len(), ids.join(","))
        }
    };
    let s0 = format!(
        "{{9cd510cd-abfc-11d4-9434-004095e12fc7,{{1,{{75,\"v1\"}},3,{},{},{}}}}}",
        slot(ROLE_CLASS, roles),
        slot(EVENT_SUB_CLASS, event_subs),
        slot(HTTP_SVC_CLASS, http_svcs),
    );
    let s1 = format!(
        "{{cf4abea6-37b2-11d4-940f-008048da11f9,{{6,{{1,{{1}},1,{}}}}}}}",
        slot(CATALOG_CLASS, catalogs),
    );
    format!("\u{feff}{{2,{{{CFG_ROOT}}},2,{s0},{s1},0}}")
}

fn multi_kind_search_information() -> String {
    let record = |uuid: &str, parent: &str, kind: usize, name: &str| {
        format!("{uuid},{parent},{kind},\"{name}\",\r\n{{1,1,\r\n{{\"en\",\"{name}\"}}\r\n}},0,0")
    };
    let records = [
        record(CFG_ROOT, NIL, 0, "Configuration"),
        record(OLD_ROLE, CFG_ROOT, 1, "ExistingRole"),
        record(OLD_EVENT_SUB, CFG_ROOT, 2, "ExistingEventSub"),
        record(OLD_HTTP_SVC, CFG_ROOT, 3, "ExistingApi"),
        record(OLD_CATALOG, CFG_ROOT, 4, "ExistingCatalog"),
    ];
    format!(
        "\u{feff}{{4,\r\n{{5,cf4abeab-37b2-11d4-940f-008048da11f9,{ROLE_CLASS},{EVENT_SUB_CLASS},{HTTP_SVC_CLASS},{CATALOG_CLASS}}},\r\n{{{},{}}}\r\n}}",
        records.len(),
        records.join(",")
    )
}

#[test]
fn multiple_registry_only_kinds_are_accepted_in_one_batch() {
    let mut client = Canned::default();
    let db = "[testdb].dbo";
    let staged_root = multi_kind_root_descriptor(
        &[OLD_ROLE, NEW_ROLE],
        &[OLD_EVENT_SUB, NEW_EVENT_SUB],
        &[OLD_HTTP_SVC, NEW_HTTP_SVC],
        &[OLD_CATALOG],
    );
    let active_root = multi_kind_root_descriptor(
        &[OLD_ROLE],
        &[OLD_EVENT_SUB],
        &[OLD_HTTP_SVC],
        &[OLD_CATALOG],
    );
    client.rule(
        SCAN,
        None,
        vec![
            vec![text(CFG_ROOT), blob(&staged_root)],
            vec![
                text(NEW_ROLE),
                blob(&common_module_descriptor(NEW_ROLE, "AddedRole")),
            ],
            vec![
                text(NEW_EVENT_SUB),
                blob(&common_module_descriptor(NEW_EVENT_SUB, "AddedEventSub")),
            ],
            vec![
                text(NEW_HTTP_SVC),
                blob(&common_module_descriptor(NEW_HTTP_SVC, "AddedApi")),
            ],
        ],
    );
    client.rule(
        &format!("FROM {db}.Config WHERE FileName = @P1"),
        Some(CFG_ROOT),
        vec![vec![blob(&active_root)]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE PartNo = 0 AND FileName LIKE"),
        None,
        vec![vec![
            text("1a621f0f-5568-4183-bd9f-f6ef670e7090.si"),
            SqlValue::Int(100),
            text("AA"),
            blob(&multi_kind_search_information()),
        ]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = @P1 AND PartNo <> 0"),
        None,
        vec![vec![SqlValue::Int(0)]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = N'siVersions'"),
        None,
        vec![vec![
            SqlValue::Int(10),
            text("BB"),
            SqlValue::Binary(si_versions().into_bytes()),
        ]],
    );
    let staged = vec![
        row(CFG_ROOT),
        row(NEW_ROLE),
        row(&format!("{NEW_ROLE}.0")),
        row(NEW_EVENT_SUB),
        row(NEW_HTTP_SVC),
        row(&format!("{NEW_HTTP_SVC}.0")),
    ];
    let active = HashMap::from([((CFG_ROOT.to_owned(), 0), row(CFG_ROOT))]);
    let analysis = analyze(&AnalysisInput {
        client: &client,
        database: "testdb",
        staged: &staged,
        active: &active,
        has_change_registrations: false,
    })
    .unwrap();
    assert!(analysis.blockers.is_empty(), "{:?}", analysis.blockers);
    assert_eq!(analysis.new.objects.len(), 3);
    assert_eq!(analysis.new.kinds[NEW_ROLE], "Role");
    assert_eq!(analysis.new.kinds[NEW_EVENT_SUB], "EventSubscription");
    assert_eq!(analysis.new.kinds[NEW_HTTP_SVC], "HTTPService");
    assert_eq!(analysis.new.search_info_records, 3);
}

#[test]
fn descriptor_with_nested_child_headers_or_non_registry_kind_or_unexpected_body_is_refused() {
    // 1. An unrecognized nested header inside a descriptor is still refused fail-closed.
    let mut client = Canned::default();
    let db = "[testdb].dbo";
    let http_with_stray_nested = format!(
        "\u{feff}{{1,{{12,{{3,{{1,0,{NEW_HTTP_SVC}}},\"NestedApi\",{{1,\"en\",\"NestedApi\"}},\"\",0,0,{NIL},0}},{{3,{{1,0,{NESTED_URL_TPL}}},\"V1\",{{1,\"en\",\"V1\"}},\"\",0,0,{NIL},0}}}},0}}"
    );
    client.rule(
        SCAN,
        None,
        vec![
            vec![
                text(CFG_ROOT),
                blob(&multi_kind_root_descriptor(
                    &[OLD_ROLE],
                    &[OLD_EVENT_SUB],
                    &[OLD_HTTP_SVC, NEW_HTTP_SVC],
                    &[OLD_CATALOG],
                )),
            ],
            vec![text(NEW_HTTP_SVC), blob(&http_with_stray_nested)],
        ],
    );
    client.rule(
        &format!("FROM {db}.Config WHERE FileName = @P1"),
        Some(CFG_ROOT),
        vec![vec![blob(&multi_kind_root_descriptor(
            &[OLD_ROLE],
            &[OLD_EVENT_SUB],
            &[OLD_HTTP_SVC],
            &[OLD_CATALOG],
        ))]],
    );
    let active = HashMap::from([((CFG_ROOT.to_owned(), 0), row(CFG_ROOT))]);
    let analysis = analyze(&AnalysisInput {
        client: &client,
        database: "testdb",
        staged: &[row(CFG_ROOT), row(NEW_HTTP_SVC)],
        active: &active,
        has_change_registrations: false,
    })
    .unwrap();
    assert!(
        analysis
            .blockers
            .iter()
            .any(|b| b.row == NEW_HTTP_SVC && b.reason.contains("nested child objects")),
        "{:?}",
        analysis.blockers
    );

    // 2. EventSubscription with an unexpected .0 body row is refused.
    let mut client2 = Canned::default();
    client2.rule(
        SCAN,
        None,
        vec![
            vec![
                text(CFG_ROOT),
                blob(&multi_kind_root_descriptor(
                    &[OLD_ROLE],
                    &[OLD_EVENT_SUB, NEW_EVENT_SUB],
                    &[OLD_HTTP_SVC],
                    &[OLD_CATALOG],
                )),
            ],
            vec![
                text(NEW_EVENT_SUB),
                blob(&common_module_descriptor(NEW_EVENT_SUB, "BadEventSub")),
            ],
        ],
    );
    client2.rule(
        &format!("FROM {db}.Config WHERE FileName = @P1"),
        Some(CFG_ROOT),
        vec![vec![blob(&multi_kind_root_descriptor(
            &[OLD_ROLE],
            &[OLD_EVENT_SUB],
            &[OLD_HTTP_SVC],
            &[OLD_CATALOG],
        ))]],
    );
    let analysis2 = analyze(&AnalysisInput {
        client: &client2,
        database: "testdb",
        staged: &[
            row(CFG_ROOT),
            row(NEW_EVENT_SUB),
            row(&format!("{NEW_EVENT_SUB}.0")),
        ],
        active: &active,
        has_change_registrations: false,
    })
    .unwrap();
    assert!(
        analysis2
            .blockers
            .iter()
            .any(|b| b.row == NEW_EVENT_SUB && b.reason.contains("no body rows")),
        "{:?}",
        analysis2.blockers
    );

    // 3. Catalog (requires DDL tables) stays refused in non-restructure apply.
    let mut client3 = Canned::default();
    client3.rule(
        SCAN,
        None,
        vec![
            vec![
                text(CFG_ROOT),
                blob(&multi_kind_root_descriptor(
                    &[OLD_ROLE],
                    &[OLD_EVENT_SUB],
                    &[OLD_HTTP_SVC],
                    &[OLD_CATALOG, NEW_CATALOG],
                )),
            ],
            vec![
                text(NEW_CATALOG),
                blob(&common_module_descriptor(NEW_CATALOG, "NewCatalog")),
            ],
        ],
    );
    client3.rule(
        &format!("FROM {db}.Config WHERE FileName = @P1"),
        Some(CFG_ROOT),
        vec![vec![blob(&multi_kind_root_descriptor(
            &[OLD_ROLE],
            &[OLD_EVENT_SUB],
            &[OLD_HTTP_SVC],
            &[OLD_CATALOG],
        ))]],
    );
    let analysis3 = analyze(&AnalysisInput {
        client: &client3,
        database: "testdb",
        staged: &[row(CFG_ROOT), row(NEW_CATALOG)],
        active: &active,
        has_change_registrations: false,
    })
    .unwrap();
    assert!(
        analysis3
            .blockers
            .iter()
            .any(|b| b.row == NEW_CATALOG && b.reason.contains("supported non-storage")),
        "{:?}",
        analysis3.blockers
    );
}

#[test]
fn http_service_and_web_service_emit_embedded_child_search_info_records_in_preorder() {
    const WEB_SVC_CLASS: &str = "8657032e-7740-4e1d-a3ba-5dd6e8afb78f";
    const WEB_OP_CLASS: &str = "36186084-c23a-43bd-876c-a3a8ba1a9622";
    const WEB_PARAM_CLASS: &str = "b78a00b2-2260-4ef5-a70c-17889cfee695";
    const HTTP_URL_CLASS: &str = "ec6896c2-9b28-42d8-9140-48491146b8ea";
    const HTTP_METHOD_CLASS: &str = "21c96ea8-c8fc-424a-a0b4-e1ffb2fa1a73";

    const OLD_WEB_SVC: &str = "66666666-2222-4333-8444-555555555551";
    const NEW_WEB_SVC: &str = "66666666-2222-4333-8444-555555555552";
    const NEW_WEB_OP: &str = "66666666-2222-4333-8444-555555555553";
    const NEW_WEB_PARAM: &str = "66666666-2222-4333-8444-555555555554";
    const NEW_HTTP_METHOD: &str = "44444444-2222-4333-8444-555555555554";

    let root = |http_ids: &[&str], web_ids: &[&str]| {
        format!(
            "\u{feff}{{2,{{{CFG_ROOT}}},1,{{9cd510cd-abfc-11d4-9434-004095e12fc7,{{1,{{75,\"v1\"}},2,{{{HTTP_SVC_CLASS},{},{}}},{{{WEB_SVC_CLASS},{},{}}}}}}},0}}",
            http_ids.len(),
            http_ids.join(","),
            web_ids.len(),
            web_ids.join(","),
        )
    };
    let http_desc = format!(
        "\u{feff}{{1,{{2,\"api\",{{3,{{1,0,{NEW_HTTP_SVC}}},\"EventsApi\",{{1,\"en\",\"Events API\"}},\"\",0,0,{NIL},0}},2,20}},1,{{{HTTP_URL_CLASS},1,{{{{0,\"/v1/events\",{{3,{{1,0,{NESTED_URL_TPL}}},\"Events\",{{1,\"en\",\"Events\"}},\"\",0,0,{NIL},0}}}},1,{{{HTTP_METHOD_CLASS},1,{{{{0,\"HandlePost\",11,{{3,{{1,0,{NEW_HTTP_METHOD}}},\"POST\",{{1,\"en\",\"POST\"}},\"\",0,0,{NIL},0}}}},0}}}}}}}}}}"
    );
    let web_desc = format!(
        "\u{feff}{{1,{{4,\"urn:test\",{{3,{{1,0,{NEW_WEB_SVC}}},\"EchoSoap\",{{1,\"en\",\"Echo SOAP\"}},\"\",0,0,{NIL},0}},{{0,0}},\"echo.1cws\",{{0}},2,20}},1,{{{WEB_OP_CLASS},1,{{{{1,{{3,{{1,0,{NEW_WEB_OP}}},\"Ping\",{{1,\"en\",\"Ping\"}},\"\",0,0,{NIL},0}},{{0}},0,0,\"Ping\",0}},1,{{{WEB_PARAM_CLASS},1,{{{{0,{{3,{{1,0,{NEW_WEB_PARAM}}},\"Token\",{{1,\"en\",\"Token\"}},\"\",0,0,{NIL},0}},{{0}},0,0}},0}}}}}}}}}}"
    );
    let si_text = format!(
        "\u{feff}{{4,\r\n{{7,cf4abeab-37b2-11d4-940f-008048da11f9,{HTTP_SVC_CLASS},{HTTP_URL_CLASS},{HTTP_METHOD_CLASS},{WEB_SVC_CLASS},{WEB_OP_CLASS},{WEB_PARAM_CLASS}}},\r\n{{3,{CFG_ROOT},{NIL},0,\"Configuration\",\r\n{{1,1,\r\n{{\"en\",\"Configuration\"}}\r\n}},0,0,{OLD_HTTP_SVC},{CFG_ROOT},1,\"OldApi\",\r\n{{1,1,\r\n{{\"en\",\"OldApi\"}}\r\n}},0,0,{OLD_WEB_SVC},{CFG_ROOT},4,\"OldSoap\",\r\n{{1,1,\r\n{{\"en\",\"OldSoap\"}}\r\n}},0,0}}\r\n}}"
    );

    let mut client = Canned::default();
    let db = "[testdb].dbo";
    client.rule(
        SCAN,
        None,
        vec![
            vec![
                text(CFG_ROOT),
                blob(&root(
                    &[OLD_HTTP_SVC, NEW_HTTP_SVC],
                    &[OLD_WEB_SVC, NEW_WEB_SVC],
                )),
            ],
            vec![text(NEW_HTTP_SVC), blob(&http_desc)],
            vec![text(NEW_WEB_SVC), blob(&web_desc)],
        ],
    );
    client.rule(
        &format!("FROM {db}.Config WHERE FileName = @P1"),
        Some(CFG_ROOT),
        vec![vec![blob(&root(&[OLD_HTTP_SVC], &[OLD_WEB_SVC]))]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE PartNo = 0 AND FileName LIKE"),
        None,
        vec![vec![
            text("1a621f0f-5568-4183-bd9f-f6ef670e7090.si"),
            SqlValue::Int(100),
            text("AA"),
            blob(&si_text),
        ]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = @P1 AND PartNo <> 0"),
        None,
        vec![vec![SqlValue::Int(0)]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = N'siVersions'"),
        None,
        vec![vec![
            SqlValue::Int(10),
            text("BB"),
            SqlValue::Binary(si_versions().into_bytes()),
        ]],
    );

    let staged = vec![
        row(CFG_ROOT),
        row(NEW_HTTP_SVC),
        row(&format!("{NEW_HTTP_SVC}.0")),
        row(NEW_WEB_SVC),
        row(&format!("{NEW_WEB_SVC}.0")),
    ];
    let active = HashMap::from([((CFG_ROOT.to_owned(), 0), row(CFG_ROOT))]);
    let analysis = analyze(&AnalysisInput {
        client: &client,
        database: "testdb",
        staged: &staged,
        active: &active,
        has_change_registrations: false,
    })
    .unwrap();
    assert!(analysis.blockers.is_empty(), "{:?}", analysis.blockers);
    assert_eq!(analysis.new.objects.len(), 2);
    assert_eq!(analysis.new.search_info_records, 6);
    let edited = si::parse(&inflate_row(&analysis.new.search_info[0].new_bytes).unwrap()).unwrap();
    let pairs: Vec<(&str, &str, usize, &str)> = edited
        .records
        .iter()
        .map(|r| (r.uuid.as_str(), r.parent.as_str(), r.kind, r.name.as_str()))
        .collect();
    assert_eq!(
        pairs,
        vec![
            (CFG_ROOT, NIL, 0, "Configuration"),
            (OLD_HTTP_SVC, CFG_ROOT, 1, "OldApi"),
            (NEW_HTTP_SVC, CFG_ROOT, 1, "EventsApi"),
            (NESTED_URL_TPL, NEW_HTTP_SVC, 2, "Events"),
            (NEW_HTTP_METHOD, NESTED_URL_TPL, 3, "POST"),
            (OLD_WEB_SVC, CFG_ROOT, 4, "OldSoap"),
            (NEW_WEB_SVC, CFG_ROOT, 4, "EchoSoap"),
            (NEW_WEB_OP, NEW_WEB_SVC, 5, "Ping"),
            (NEW_WEB_PARAM, NEW_WEB_OP, 6, "Token"),
        ]
    );
}

#[test]
fn cache_backed_nonstorage_kinds_update_all_derived_params_caches_and_siversions() {
    use crate::restructure::caches::help_props::HelpProps;
    use crate::restructure::caches::plan::rows as cache_rows;
    use crate::restructure::caches::synonyms::Synonyms;
    use ibcmd_restructure::service_cache::{CACHE_C40AAFD6, CACHE_CF8B5E0F, CACHE_E05C0074};

    const COMMON_FORM_CLASS: &str = "07ee8426-87f1-11d5-b99c-0050bae0a95d";
    const FO_CLASS: &str = "af547940-3268-434f-a3e7-e47d6d2638c3";
    const CMD_GROUP_CLASS: &str = "1c57eabe-7349-44b3-b1de-ebfeab67b47d";
    const COMMON_CMD_CLASS: &str = "2f1a5187-fb0e-4b05-9489-dc5dd6412348";
    const SUBSYSTEM_CLASS: &str = "37f2fa9a-b276-11d4-9435-004095e12fc7";

    const OLD_CF: &str = "71111111-2222-4333-8444-555555555551";
    const NEW_CF: &str = "71111111-2222-4333-8444-555555555552";
    const OLD_FO: &str = "72222222-2222-4333-8444-555555555551";
    const NEW_FO: &str = "72222222-2222-4333-8444-555555555552";
    const OLD_CG: &str = "73333333-2222-4333-8444-555555555551";
    const NEW_CG: &str = "73333333-2222-4333-8444-555555555552";
    const OLD_CC: &str = "74444444-2222-4333-8444-555555555551";
    const NEW_CC: &str = "74444444-2222-4333-8444-555555555552";
    const OLD_SUB: &str = "75555555-2222-4333-8444-555555555551";
    const NEW_SUB: &str = "75555555-2222-4333-8444-555555555552";

    let root = |cf: &[&str], fo: &[&str], cg: &[&str], cc: &[&str], sub: &[&str]| {
        format!(
            "\u{feff}{{2,{{{CFG_ROOT}}},1,{{9cd510cd-abfc-11d4-9434-004095e12fc7,{{1,{{75,\"v1\"}},5,{{{COMMON_FORM_CLASS},{},{}}},{{{FO_CLASS},{},{}}},{{{CMD_GROUP_CLASS},{},{}}},{{{COMMON_CMD_CLASS},{},{}}},{{{SUBSYSTEM_CLASS},{},{}}}}}}},0}}",
            cf.len(),
            cf.join(","),
            fo.len(),
            fo.join(","),
            cg.len(),
            cg.join(","),
            cc.len(),
            cc.join(","),
            sub.len(),
            sub.join(","),
        )
    };

    let cf_desc = format!(
        "\u{feff}{{1,{{4,{{13,{{3,{{1,0,{NEW_CF}}},\"AddedForm\",{{1,\"en\",\"Added form\"}},\"\",0,0,{NIL},0}},1,1,{{0}}}},{{0}},{{1,\"en\",\"Form explanation\"}},1}},0}}"
    );
    let fo_desc = format!(
        "\u{feff}{{1,{{2,{{3,{{1,0,{NEW_FO}}},\"AddedFO\",{{1,\"en\",\"Added FO\"}},\"\",0,0,{NIL},0}},{NIL},{{0,1,{{\"#\",3ea29ea5-66f6-4e3b-8595-d8940db766a2,{{0,{OLD_SUB}}}}}}},0}},0}}"
    );
    let cg_desc = format!(
        "\u{feff}{{1,{{3,{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},2,3,{{1,\"en\",\"Group tip\"}},{{0}},{{3,{{1,0,{NEW_CG}}},\"AddedGroup\",{{1,\"en\",\"Added group\"}},\"\",0,0,{NIL},0}}}},0}}"
    );
    let cc_desc = format!(
        "\u{feff}{{1,{{2,{{1,{{2,{NEW_CC},078a6af8-d22c-4248-9c33-7e90075a3d2c}},{{9,{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},3,{{1,\"en\",\"Cmd tip\"}},1,{{0,0,0}},0,{{1,{OLD_CG}}},{{\"Pattern\"}},{{3,{{1,0,{NEW_CC}}},\"AddedCmd\",{{1,\"en\",\"Added cmd\"}},\"\",0,0,{NIL},0}},1,0,0}}}}}},0}}"
    );
    let sub_desc = format!(
        "\u{feff}{{1,{{22,{{3,{{1,0,{NEW_SUB}}},\"AddedSub\",{{1,\"en\",\"Added sub\"}},\"\",0,0,{NIL},0}},0,{{0,0}},1,{{4,0,{{0}},\"\",-1,-1,1,0,\"\"}},{{1,\"en\",\"Sub explanation\"}},{{0,2,{{\"#\",3ea29ea5-66f6-4e3b-8595-d8940db766a2,{{0,{OLD_CF}}}}},{{\"#\",3ea29ea5-66f6-4e3b-8595-d8940db766a2,{{0,{OLD_CC}}}}}}},1}},1,{{{SUBSYSTEM_CLASS},0}}}}"
    );

    let si_text = format!(
        "\u{feff}{{4,\r\n{{6,cf4abeab-37b2-11d4-940f-008048da11f9,{COMMON_FORM_CLASS},{FO_CLASS},{CMD_GROUP_CLASS},{COMMON_CMD_CLASS},{SUBSYSTEM_CLASS}}},\r\n{{6,{CFG_ROOT},{NIL},0,\"Configuration\",\r\n{{1,1,\r\n{{\"en\",\"Configuration\"}}\r\n}},0,0,{OLD_CF},{CFG_ROOT},1,\"OldForm\",\r\n{{1,1,\r\n{{\"en\",\"OldForm\"}}\r\n}},0,1,{OLD_FO},{CFG_ROOT},2,\"OldFO\",\r\n{{1,1,\r\n{{\"en\",\"OldFO\"}}\r\n}},0,0,{OLD_CG},{CFG_ROOT},3,\"OldGroup\",\r\n{{1,1,\r\n{{\"en\",\"OldGroup\"}}\r\n}},0,0,{OLD_CC},{CFG_ROOT},4,\"OldCmd\",\r\n{{1,1,\r\n{{\"en\",\"OldCmd\"}}\r\n}},0,0,{OLD_SUB},{CFG_ROOT},5,\"OldSub\",\r\n{{1,1,\r\n{{\"en\",\"OldSub\"}}\r\n}},0,1}}\r\n}}"
    );
    let empty_help_props = "\u{feff}{0,{0}}";
    let empty_fo_cache = "\u{feff}{0,{0}}";
    let empty_sub_cache = "\u{feff}{1,{0},{0}}";
    let empty_synonyms = "\u{feff}{0,{0},{0},{0},{0},{0},{0},{0},{0}}";
    let all_si_versions = format!(
        "\u{feff}{{0,6,\"1a621f0f-5568-4183-bd9f-f6ef670e7090.si\",11111111-1111-1111-1111-111111111111,\"{}\",11111111-1111-1111-1111-111111111112,\"{}\",11111111-1111-1111-1111-111111111113,\"{}\",11111111-1111-1111-1111-111111111114,\"{}\",11111111-1111-1111-1111-111111111115,\"{}\",11111111-1111-1111-1111-111111111116}}",
        cache_rows::HELP_PROPS,
        CACHE_E05C0074,
        CACHE_CF8B5E0F,
        CACHE_C40AAFD6,
        cache_rows::SYNONYMS,
    );

    let mut client = Canned::default();
    let db = "[testdb].dbo";
    client.rule(
        SCAN,
        None,
        vec![
            vec![
                text(CFG_ROOT),
                blob(&root(
                    &[OLD_CF, NEW_CF],
                    &[OLD_FO, NEW_FO],
                    &[OLD_CG, NEW_CG],
                    &[OLD_CC, NEW_CC],
                    &[OLD_SUB, NEW_SUB],
                )),
            ],
            vec![text(NEW_CF), blob(&cf_desc)],
            vec![text(NEW_FO), blob(&fo_desc)],
            vec![text(NEW_CG), blob(&cg_desc)],
            vec![text(NEW_CC), blob(&cc_desc)],
            vec![text(NEW_SUB), blob(&sub_desc)],
        ],
    );
    client.rule(
        &format!("FROM {db}.Config WHERE FileName = @P1"),
        Some(CFG_ROOT),
        vec![vec![blob(&root(
            &[OLD_CF],
            &[OLD_FO],
            &[OLD_CG],
            &[OLD_CC],
            &[OLD_SUB],
        ))]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE PartNo = 0 AND FileName LIKE"),
        None,
        vec![vec![
            text("1a621f0f-5568-4183-bd9f-f6ef670e7090.si"),
            SqlValue::Int(100),
            text("AA"),
            blob(&si_text),
        ]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = @P1 AND PartNo <> 0"),
        None,
        vec![vec![SqlValue::Int(0)]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = @P1 AND PartNo != 0"),
        None,
        vec![vec![SqlValue::Int(0)]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = N'siVersions'"),
        None,
        vec![vec![
            SqlValue::Int(100),
            text("VV"),
            SqlValue::Binary(all_si_versions.into_bytes()),
        ]],
    );
    for (file_name, body) in [
        (cache_rows::HELP_PROPS, empty_help_props),
        (CACHE_E05C0074, empty_help_props),
        (CACHE_CF8B5E0F, empty_fo_cache),
        (CACHE_C40AAFD6, empty_sub_cache),
        (cache_rows::SYNONYMS, empty_synonyms),
    ] {
        client.rule(
            &format!("FROM {db}.Params WHERE FileName = @P1 AND PartNo = 0"),
            Some(file_name),
            vec![vec![SqlValue::Int(20), text("CC"), blob(body)]],
        );
    }

    let staged = vec![
        row(CFG_ROOT),
        row(NEW_CF),
        row(&format!("{NEW_CF}.0")),
        row(&format!("{NEW_CF}.1")),
        row(NEW_FO),
        row(NEW_CG),
        row(NEW_CC),
        row(&format!("{NEW_CC}.2")),
        row(NEW_SUB),
        row(&format!("{NEW_SUB}.0")),
    ];
    let active = HashMap::from([((CFG_ROOT.to_owned(), 0), row(CFG_ROOT))]);
    let analysis = analyze(&AnalysisInput {
        client: &client,
        database: "testdb",
        staged: &staged,
        active: &active,
        has_change_registrations: false,
    })
    .unwrap();
    assert!(analysis.blockers.is_empty(), "{:?}", analysis.blockers);
    assert_eq!(analysis.new.objects.len(), 5);
    assert_eq!(analysis.new.search_info_records, 5);
    // main.si + 5 derived caches + siVersions = 7 ParamsRewrites
    assert_eq!(analysis.new.search_info.len(), 7);

    let by_name: HashMap<&str, &Vec<u8>> = analysis
        .new
        .search_info
        .iter()
        .map(|rw| (rw.file_name.as_str(), &rw.new_bytes))
        .collect();

    // 1. main.si flags
    let main_plain = inflate_row(by_name["1a621f0f-5568-4183-bd9f-f6ef670e7090.si"]).unwrap();
    let main_edited = si::parse(&main_plain).unwrap();
    let cf_rec = &main_edited.records[main_edited.index_of(NEW_CF).unwrap()];
    assert!(
        std::str::from_utf8(&main_plain[cf_rec.start..cf_rec.end])
            .unwrap()
            .ends_with(",1,1"),
        "{}",
        std::str::from_utf8(&main_plain[cf_rec.start..cf_rec.end]).unwrap()
    );
    let sub_rec = &main_edited.records[main_edited.index_of(NEW_SUB).unwrap()];
    assert!(
        std::str::from_utf8(&main_plain[sub_rec.start..sub_rec.end])
            .unwrap()
            .ends_with(",0,1"),
        "{}",
        std::str::from_utf8(&main_plain[sub_rec.start..sub_rec.end]).unwrap()
    );

    // 2. HELP_PROPS has CommonForm (15 + 0), CommandGroup (13, 14, 17), Subsystem (12 + 0)
    let help = HelpProps::parse(&inflate_row(by_name[cache_rows::HELP_PROPS]).unwrap()).unwrap();
    assert_eq!(help.entries.len(), 3);
    assert!(
        help.entries
            .iter()
            .any(|e| e.key == NEW_CF && e.props.len() == 2)
    );
    assert!(
        help.entries
            .iter()
            .any(|e| e.key == NEW_CG && e.props.len() == 3)
    );
    assert!(
        help.entries
            .iter()
            .any(|e| e.key == NEW_SUB && e.props.len() == 2)
    );

    // 3. CACHE_E05C0074 has CommandGroup + CommonCommand
    let cmd_props = HelpProps::parse(&inflate_row(by_name[CACHE_E05C0074]).unwrap()).unwrap();
    assert_eq!(cmd_props.entries.len(), 2);
    assert!(cmd_props.entries.iter().any(|e| e.key == NEW_CG));
    assert!(cmd_props.entries.iter().any(|e| e.key == NEW_CC));

    // 4. CACHE_CF8B5E0F maps OLD_SUB -> NEW_FO
    let fo_text = String::from_utf8(inflate_row(by_name[CACHE_CF8B5E0F]).unwrap()).unwrap();
    assert!(
        fo_text.contains(OLD_SUB) && fo_text.contains(NEW_FO),
        "{fo_text}"
    );

    // 5. CACHE_C40AAFD6 lists NEW_SUB with reversed content (OLD_CC before OLD_CF) and UseOneCommand
    let sub_text = String::from_utf8(inflate_row(by_name[CACHE_C40AAFD6]).unwrap()).unwrap();
    assert!(sub_text.contains(NEW_SUB), "{sub_text}");
    assert!(
        sub_text.find(OLD_CC).unwrap() < sub_text.find(OLD_CF).unwrap(),
        "content must be reversed: {sub_text}"
    );

    // 6. SYNONYMS section 7 holds both CommonForm and Subsystem explanations
    let syns = Synonyms::parse(&inflate_row(by_name[cache_rows::SYNONYMS]).unwrap()).unwrap();
    assert_eq!(syns.sections[7].entries.len(), 2);
}

#[test]
fn generated_nonstorage_kinds_update_type_index_help_props_synonyms_and_siversions() {
    use crate::restructure::caches::help_props::HelpProps;
    use crate::restructure::caches::plan::rows as cache_rows;
    use crate::restructure::caches::synonyms::Synonyms;
    use crate::restructure::caches::type_index::TypeIndex;
    use ibcmd_schema::metadata_kind::{
        DATA_PROCESSOR_CLASS, INTEGRATION_SERVICE_CLASS, REPORT_CLASS, WS_REFERENCE_CLASS,
    };

    const OLD_DP: &str = "81111111-2222-4333-8444-555555555551";
    const NEW_DP: &str = "81111111-2222-4333-8444-555555555552";
    const OLD_RPT: &str = "82222222-2222-4333-8444-555555555551";
    const NEW_RPT: &str = "82222222-2222-4333-8444-555555555552";
    const OLD_WSR: &str = "83333333-2222-4333-8444-555555555551";
    const NEW_WSR: &str = "83333333-2222-4333-8444-555555555552";
    const OLD_INT: &str = "84444444-2222-4333-8444-555555555551";
    const NEW_INT: &str = "84444444-2222-4333-8444-555555555552";

    const DP_OBJ_T: &str = "91111111-2222-4333-8444-555555555501";
    const DP_OBJ_V: &str = "91111111-2222-4333-8444-555555555502";
    const DP_MGR_T: &str = "91111111-2222-4333-8444-555555555503";
    const DP_MGR_V: &str = "91111111-2222-4333-8444-555555555504";
    const DP_FORM: &str = "91111111-2222-4333-8444-555555555505";

    const RPT_OBJ_T: &str = "92222222-2222-4333-8444-555555555501";
    const RPT_OBJ_V: &str = "92222222-2222-4333-8444-555555555502";
    const RPT_MGR_T: &str = "92222222-2222-4333-8444-555555555503";
    const RPT_MGR_V: &str = "92222222-2222-4333-8444-555555555504";
    const RPT_DCS: &str = "92222222-2222-4333-8444-555555555505";

    const WSR_T: &str = "93333333-2222-4333-8444-555555555501";
    const WSR_V: &str = "93333333-2222-4333-8444-555555555502";

    const INT_T: &str = "94444444-2222-4333-8444-555555555501";
    const INT_V: &str = "94444444-2222-4333-8444-555555555502";

    const OLD_T1: &str = "a1111111-2222-4333-8444-555555555501";
    const OLD_V1: &str = "a1111111-2222-4333-8444-555555555502";
    const OLD_T2: &str = "a1111111-2222-4333-8444-555555555503";
    const OLD_V2: &str = "a1111111-2222-4333-8444-555555555504";

    let root = |dp: &[&str], rpt: &[&str], wsr: &[&str], int: &[&str]| {
        format!(
            "\u{feff}{{2,{{{CFG_ROOT}}},1,{{9cd510cd-abfc-11d4-9434-004095e12fc7,{{1,{{75,\"v1\"}},4,{{{DATA_PROCESSOR_CLASS},{},{}}},{{{REPORT_CLASS},{},{}}},{{{WS_REFERENCE_CLASS},{},{}}},{{{INTEGRATION_SERVICE_CLASS},{},{}}}}}}},0}}",
            dp.len(),
            dp.join(","),
            rpt.len(),
            rpt.join(","),
            wsr.len(),
            wsr.join(","),
            int.len(),
            int.join(","),
        )
    };

    let dp_desc = format!(
        "\u{feff}{{1,{{17,{DP_OBJ_T},{DP_OBJ_V},{{0,{{3,{{1,0,{NEW_DP}}},\"AddedProcessor\",{{1,\"en\",\"Added processor\"}},\"\",0,0,{NIL},0}}}},{DP_FORM},1,1,{DP_MGR_T},{DP_MGR_V},{NIL},{{1,\"en\",\"Extended processor\"}},{{1,\"en\",\"Processor explanation\"}}}},0}}"
    );
    let rpt_desc = format!(
        "\u{feff}{{1,{{19,{RPT_OBJ_T},{RPT_OBJ_V},{{0,{{3,{{1,0,{NEW_RPT}}},\"AddedReport\",{{1,\"en\",\"Added report\"}},\"\",0,0,{NIL},0}}}},{NIL},{RPT_DCS},{NIL},1,{NIL},{NIL},{NIL},0,{RPT_MGR_T},{RPT_MGR_V},{NIL},{{1,\"en\",\"Extended report\"}},{{0}},{NIL}}},0}}"
    );
    let wsr_desc = format!(
        "\u{feff}{{1,{{2,{{\"https://example.test/svc?wsdl\",0}},{{3,{{1,0,{NEW_WSR}}},\"AddedWsRef\",{{1,\"en\",\"Added WS ref\"}},\"\",0,0,{NIL},0}},{WSR_T},{WSR_V}}},0}}"
    );
    let int_desc = format!(
        "\u{feff}{{1,{{0,{{3,{{1,0,{NEW_INT}}},\"AddedIntSvc\",{{1,\"en\",\"Added integration\"}},\"\",0,0,{NIL},0}},{INT_T},{INT_V},\"\"}},1,{{acb7e81f-0637-4ebd-88ff-954ba075ae51,0}}}}"
    );

    let si_text = format!(
        "\u{feff}{{4,\r\n{{5,cf4abeab-37b2-11d4-940f-008048da11f9,{DATA_PROCESSOR_CLASS},{REPORT_CLASS},{WS_REFERENCE_CLASS},{INTEGRATION_SERVICE_CLASS}}},\r\n{{5,{CFG_ROOT},{NIL},0,\"Configuration\",\r\n{{1,1,\r\n{{\"en\",\"Configuration\"}}\r\n}},0,0,{OLD_DP},{CFG_ROOT},1,\"OldProcessor\",\r\n{{1,1,\r\n{{\"en\",\"OldProcessor\"}}\r\n}},0,1,{OLD_RPT},{CFG_ROOT},2,\"OldReport\",\r\n{{1,1,\r\n{{\"en\",\"OldReport\"}}\r\n}},0,1,{OLD_WSR},{CFG_ROOT},3,\"OldWsRef\",\r\n{{1,1,\r\n{{\"en\",\"OldWsRef\"}}\r\n}},0,0,{OLD_INT},{CFG_ROOT},4,\"OldIntSvc\",\r\n{{1,1,\r\n{{\"en\",\"OldIntSvc\"}}\r\n}},0,0}}\r\n}}"
    );
    let initial_type_index = format!(
        "\u{feff}{{1,{{4,{DATA_PROCESSOR_CLASS},1,{OLD_DP},2,{OLD_T1},{OLD_V1},0,{OLD_T2},{OLD_V2},1,{REPORT_CLASS},1,{OLD_RPT},2,{OLD_T1},{OLD_V1},0,{OLD_T2},{OLD_V2},1,{WS_REFERENCE_CLASS},1,{OLD_WSR},1,{OLD_T1},{OLD_V1},0,{INTEGRATION_SERVICE_CLASS},1,{OLD_INT},1,{OLD_T1},{OLD_V1},0}}}}"
    );
    let empty_help_props = "\u{feff}{0,{0}}";
    let empty_synonyms = "\u{feff}{0,{0},{0},{0},{0},{0},{0},{0},{0}}";
    let all_si_versions = format!(
        "\u{feff}{{0,4,\"1a621f0f-5568-4183-bd9f-f6ef670e7090.si\",11111111-1111-1111-1111-111111111111,\"{}\",11111111-1111-1111-1111-111111111112,\"{}\",11111111-1111-1111-1111-111111111113,\"{}\",11111111-1111-1111-1111-111111111114}}",
        cache_rows::HELP_PROPS,
        cache_rows::SYNONYMS,
        cache_rows::TYPE_INDEX,
    );

    let mut client = Canned::default();
    let db = "[testdb].dbo";
    client.rule(
        SCAN,
        None,
        vec![
            vec![
                text(CFG_ROOT),
                blob(&root(
                    &[OLD_DP, NEW_DP],
                    &[OLD_RPT, NEW_RPT],
                    &[OLD_WSR, NEW_WSR],
                    &[OLD_INT, NEW_INT],
                )),
            ],
            vec![text(NEW_DP), blob(&dp_desc)],
            vec![text(NEW_RPT), blob(&rpt_desc)],
            vec![text(NEW_WSR), blob(&wsr_desc)],
            vec![text(NEW_INT), blob(&int_desc)],
        ],
    );
    client.rule(
        &format!("FROM {db}.Config WHERE FileName = @P1"),
        Some(CFG_ROOT),
        vec![vec![blob(&root(
            &[OLD_DP],
            &[OLD_RPT],
            &[OLD_WSR],
            &[OLD_INT],
        ))]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE PartNo = 0 AND FileName LIKE"),
        None,
        vec![vec![
            text("1a621f0f-5568-4183-bd9f-f6ef670e7090.si"),
            SqlValue::Int(100),
            text("AA"),
            blob(&si_text),
        ]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = @P1 AND PartNo <> 0"),
        None,
        vec![vec![SqlValue::Int(0)]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = @P1 AND PartNo != 0"),
        None,
        vec![vec![SqlValue::Int(0)]],
    );
    client.rule(
        &format!("FROM {db}.Params WHERE FileName = N'siVersions'"),
        None,
        vec![vec![
            SqlValue::Int(100),
            text("VV"),
            SqlValue::Binary(all_si_versions.into_bytes()),
        ]],
    );
    for (file_name, body) in [
        (cache_rows::HELP_PROPS, empty_help_props),
        (cache_rows::SYNONYMS, empty_synonyms),
        (cache_rows::TYPE_INDEX, initial_type_index.as_str()),
    ] {
        client.rule(
            &format!("FROM {db}.Params WHERE FileName = @P1 AND PartNo = 0"),
            Some(file_name),
            vec![vec![SqlValue::Int(20), text("CC"), blob(body)]],
        );
    }

    let staged = vec![
        row(CFG_ROOT),
        row(NEW_DP),
        row(&format!("{NEW_DP}.0")),
        row(&format!("{NEW_DP}.1")),
        row(&format!("{NEW_DP}.2")),
        row(NEW_RPT),
        row(&format!("{NEW_RPT}.0")),
        row(&format!("{NEW_RPT}.2")),
        row(NEW_WSR),
        row(&format!("{NEW_WSR}.0")),
        row(NEW_INT),
        row(&format!("{NEW_INT}.0")),
    ];
    let active = HashMap::from([((CFG_ROOT.to_owned(), 0), row(CFG_ROOT))]);
    let analysis = analyze(&AnalysisInput {
        client: &client,
        database: "testdb",
        staged: &staged,
        active: &active,
        has_change_registrations: false,
    })
    .unwrap();
    assert!(analysis.blockers.is_empty(), "{:?}", analysis.blockers);
    assert_eq!(analysis.new.objects.len(), 4);
    assert_eq!(analysis.new.search_info_records, 4);
    // main.si + HELP_PROPS + SYNONYMS + TYPE_INDEX + siVersions = 5 ParamsRewrites
    assert_eq!(analysis.new.search_info.len(), 5);

    let by_name: HashMap<&str, &Vec<u8>> = analysis
        .new
        .search_info
        .iter()
        .map(|rw| (rw.file_name.as_str(), &rw.new_bytes))
        .collect();

    // 1. main.si flags
    let main_plain = inflate_row(by_name["1a621f0f-5568-4183-bd9f-f6ef670e7090.si"]).unwrap();
    let main_edited = si::parse(&main_plain).unwrap();
    let dp_rec = &main_edited.records[main_edited.index_of(NEW_DP).unwrap()];
    assert!(
        std::str::from_utf8(&main_plain[dp_rec.start..dp_rec.end])
            .unwrap()
            .ends_with(",1,1")
    );
    let rpt_rec = &main_edited.records[main_edited.index_of(NEW_RPT).unwrap()];
    assert!(
        std::str::from_utf8(&main_plain[rpt_rec.start..rpt_rec.end])
            .unwrap()
            .ends_with(",0,1")
    );

    // 2. TYPE_INDEX (2203278d) has all 4 sections updated with exact slots
    let ti = TypeIndex::parse(&inflate_row(by_name[cache_rows::TYPE_INDEX]).unwrap()).unwrap();
    let dp_sec = ti.section(DATA_PROCESSOR_CLASS).unwrap();
    let dp_entry = dp_sec.entries.iter().find(|e| e.object == NEW_DP).unwrap();
    assert_eq!(dp_entry.types.len(), 2);
    assert_eq!(dp_entry.types[0].type_id, DP_OBJ_T);
    assert_eq!(dp_entry.types[1].type_id, DP_MGR_T);

    let rpt_sec = ti.section(REPORT_CLASS).unwrap();
    let rpt_entry = rpt_sec
        .entries
        .iter()
        .find(|e| e.object == NEW_RPT)
        .unwrap();
    assert_eq!(rpt_entry.types.len(), 2);
    assert_eq!(rpt_entry.types[0].type_id, RPT_OBJ_T);
    assert_eq!(rpt_entry.types[1].type_id, RPT_MGR_T);

    let wsr_sec = ti.section(WS_REFERENCE_CLASS).unwrap();
    let wsr_entry = wsr_sec
        .entries
        .iter()
        .find(|e| e.object == NEW_WSR)
        .unwrap();
    assert_eq!(wsr_entry.types.len(), 1);
    assert_eq!(wsr_entry.types[0].type_id, WSR_T);

    let int_sec = ti.section(INTEGRATION_SERVICE_CLASS).unwrap();
    let int_entry = int_sec
        .entries
        .iter()
        .find(|e| e.object == NEW_INT)
        .unwrap();
    assert_eq!(int_entry.types.len(), 1);
    assert_eq!(int_entry.types[0].type_id, INT_T);

    // 3. HELP_PROPS has DataProcessor (4, 11, 0) and Report (4, 11, 9); WSReference/IntegrationService absent
    let help = HelpProps::parse(&inflate_row(by_name[cache_rows::HELP_PROPS]).unwrap()).unwrap();
    assert_eq!(help.entries.len(), 2);
    assert!(
        help.entries
            .iter()
            .any(|e| e.key == NEW_DP && e.props.len() == 3)
    );
    assert!(
        help.entries
            .iter()
            .any(|e| e.key == NEW_RPT && e.props.len() == 3)
    );

    // 4. SYNONYMS section 0 has ExtendedPresentation (DP + Report) and section 7 has Explanation (DP)
    let syns = Synonyms::parse(&inflate_row(by_name[cache_rows::SYNONYMS]).unwrap()).unwrap();
    assert_eq!(syns.sections[0].entries.len(), 2);
    assert_eq!(syns.sections[7].entries.len(), 1);
}

#[test]
fn new_data_processor_with_prepopulated_forms_fails_closed() {
    const NEW_DP: &str = "85555555-2222-4333-8444-555555555552";
    const OWNED_FORM: &str = "85555555-2222-4333-8444-555555555599";
    let dp_with_form = format!(
        "\u{feff}{{1,{{17,91111111-2222-4333-8444-555555555501,91111111-2222-4333-8444-555555555502,{{0,{{3,{{1,0,{NEW_DP}}},\"ProcWithForm\",{{1,\"en\",\"Proc\"}},\"\",0,0,{NIL},0}}}},{OWNED_FORM},1,0,91111111-2222-4333-8444-555555555503,91111111-2222-4333-8444-555555555504,{NIL},{{0}},{{0}}}},1,{{d5b0e5ed-256d-401c-9c36-f630cafd8a62,1,{OWNED_FORM}}}}}"
    );
    let err = crate::mssql_config_apply::objects::describe(
        "DataProcessor",
        NEW_DP,
        dp_with_form.as_bytes(),
    )
    .unwrap_err();
    assert!(err.contains("owned forms or templates"), "{err}");
}
