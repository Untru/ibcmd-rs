//! `ibcmd-rs serve --stdio` driven through its pipes, as an editor drives it,
//! on offline infobases: folders of stored Config rows (`--rows-dir`) built
//! here from the `.cf` fixtures -- each top-level CF entry becomes
//! `<name>__part0.bin` holding its packed (raw deflate) bytes, the layout
//! `metadata_model::audit::read_stored_row` reads. No SQL Server is needed.
//!
//! The files the server exports must be the command line's: `cf export` of
//! the same file (the full export) and `mssql-dump-config --rows-dir
//! --object` (the selective one), byte for byte.

mod common;
#[path = "common/translation_preview_fixture.rs"]
mod translation_preview_fixture;

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_ibcmd-rs");

#[test]
fn translation_preview_uses_the_same_fixture_decisions_as_the_cli() {
    let corpus = Corpus::new("translation-preview");
    translation_preview_fixture::prepare(&corpus.root, &corpus.settings);
    let expected =
        translation_preview_fixture::expected(&corpus.root, translation_preview_fixture::INTERFACE);
    let mut server = Server::start(&corpus);
    server.ok("initialize", json!({"protocolVersion":"1.4"}));
    let profiles = server.ok("translation/list", json!({}));
    assert_eq!(profiles["profiles"][0]["id"], "test");
    assert_eq!(profiles["profiles"][0]["targetLanguages"], json!(["ro"]));
    let report = server.ok(
        "translation/preview",
        json!({"profile":"test","targetLanguage":"ro"}),
    );
    assert_eq!(report["inventory"], expected);
    let forbidden = server.error(
        "translation/preview",
        json!({"profile":"test","targetLanguage":"ro","path":"outside"}),
    );
    assert_eq!(forbidden, ibcmd_rs::server::rpc::codes::INVALID_PARAMS);
    translation_preview_fixture::set_designer_language_code(&corpus.root, "de");
    assert_eq!(
        server.error(
            "translation/preview",
            json!({"profile":"test","targetLanguage":"ro"})
        ),
        ibcmd_rs::server::rpc::codes::OPERATION_FAILED,
    );
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

#[test]
fn translation_model_preview_matches_the_edt_cli() {
    let corpus = Corpus::new("translation-preview-model");
    translation_preview_fixture::prepare_model(&corpus.root, &corpus.settings);
    let expected =
        translation_preview_fixture::expected(&corpus.root, translation_preview_fixture::MODEL);
    let mut server = Server::start(&corpus);
    server.ok("initialize", json!({"protocolVersion":"1.4"}));
    let profiles = server.ok("translation/list", json!({}));
    assert_eq!(profiles["profiles"][0]["mode"], "model");
    let report = server.ok(
        "translation/preview",
        json!({"profile":"test","targetLanguage":"en"}),
    );
    assert_eq!(report["inventory"], expected);
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

#[test]
fn translation_preview_uses_the_configured_edt_base() {
    let corpus = Corpus::new("translation-preview-bound");
    translation_preview_fixture::prepare_bound(&corpus.root, &corpus.settings);
    let expected = translation_preview_fixture::expected_bound(&corpus.root);
    let mut server = Server::start(&corpus);
    server.ok("initialize", json!({"protocolVersion":"1.4"}));
    let report = server.ok(
        "translation/preview",
        json!({"profile":"test","targetLanguage":"ro"}),
    );
    assert_eq!(report["inventory"], expected);
    assert_eq!(
        report["sourceRoots"]["LocalOwner"],
        json!(corpus.root.join("source"))
    );
    assert_eq!(
        report["sourceRoots"]["BaseOwner"],
        json!(corpus.root.join("base"))
    );
    fs::write(
        corpus.root.join("base/.project"),
        "<projectDescription><name>WrongBase</name></projectDescription>",
    )
    .unwrap();
    assert_eq!(
        server.error(
            "translation/preview",
            json!({"profile":"test","targetLanguage":"ro"})
        ),
        ibcmd_rs::server::rpc::codes::OPERATION_FAILED
    );
    fs::write(
        corpus.root.join("base/.project"),
        "<projectDescription><name>PortableBase</name></projectDescription>",
    )
    .unwrap();
    translation_preview_fixture::set_bound_source_extension(&corpus.root, false);
    assert_eq!(
        server.error(
            "translation/preview",
            json!({"profile":"test","targetLanguage":"ro"})
        ),
        ibcmd_rs::server::rpc::codes::OPERATION_FAILED
    );
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

/// (infobase id, fixture): a configuration with `Ext` bodies of its own,
/// a language and two common forms; constants, defined types, an exchange
/// plan and session parameters; a document and an information register.
const FIXTURES: &[(&str, &str)] = &[
    ("demo", "home_page/one_column/input.cf"),
    ("ep", "upgrade/exchange_plan/current.cf"),
    ("mf", "main_filter/cf/input.cf"),
];

/// Writes the rows of `cf` into `dir` as `--rows-dir` reads them.
fn rows_dir(cf: &Path, dir: &Path) {
    let limits =
        ibcmd_core::limits::ResourceLimits::for_input_bytes(fs::metadata(cf).unwrap().len());
    let profile = ibcmd_core::artifact::StorageProfileId::parse("storage:cf-cli").unwrap();
    let archive =
        ibcmd_cf::archive::decode_packed_archive(fs::File::open(cf).unwrap(), limits, profile)
            .unwrap();
    fs::create_dir_all(dir).unwrap();
    for entry in archive.entries() {
        fs::write(
            dir.join(format!("{}__part0.bin", entry.name())),
            entry.payload(),
        )
        .unwrap();
    }
}

/// The full export of the command line, without `ConfigDumpInfo.xml` (only
/// a full export writes it).
fn reference(cf: &Path, dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let output = common::export(cf, dir);
    assert!(
        output.status.success(),
        "cf export failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let mut files = common::files(dir);
    assert!(files.remove("ConfigDumpInfo.xml").is_some());
    files
}

/// One test's infobases: rows folders, references and a settings file.
struct Corpus {
    root: PathBuf,
    settings: PathBuf,
    /// Removes `root` with the corpus, also when the test fails; `None` for
    /// a corpus kept on purpose or one in another fixture's folder.
    _scratch: Option<common::Scratch>,
}

impl Corpus {
    fn new(tag: &str) -> Self {
        let scratch = common::temp_dir(&format!("editor-server-{tag}"));
        let mut corpus = Self::fill(scratch.to_path_buf());
        corpus._scratch = Some(scratch);
        corpus
    }

    /// The corpus in the fixed folder `ibcmd-external-editor-server-<tag>`,
    /// left in place after the test: the VS Code tests read the `protocol`
    /// corpus's `rows/demo` (`IBCMD_TEST_ROWS`, editors/vscode/README.md) and
    /// the `export` corpus's `rows/demo` and `reference/demo`
    /// (`editors/vscode/test/real.test.js`, `source-host-suite.js`).
    fn kept(tag: &str) -> Self {
        Self::fill(common::kept_temp_dir(&format!("editor-server-{tag}")))
    }

    fn fill(root: PathBuf) -> Self {
        for (id, fixture) in FIXTURES {
            let cf = common::fixture(fixture);
            rows_dir(&cf, &root.join("rows").join(id));
        }
        // The first infobase comes from the settings file, with its rows
        // folder relative to the file; the others from `initialize`.
        let settings = root.join("ibcmd-rs.toml");
        fs::write(
            &settings,
            "platform = \"8.3.27\"\n\n[[database]]\nname = \"demo\"\nplatform = \"8.3.27\"\nrows-dir = \"rows/demo\"\n\n[[database]]\nserver = \"sql01\"\nname = \"bsp_*\"\nplatform = \"8.3.27\"\n",
        )
        .unwrap();
        Self {
            root,
            settings,
            _scratch: None,
        }
    }

    fn rows(&self, id: &str) -> PathBuf {
        self.root.join("rows").join(id)
    }

    fn reference(&self, id: &str) -> (PathBuf, BTreeMap<String, Vec<u8>>) {
        let fixture = FIXTURES.iter().find(|(of, _)| *of == id).unwrap().1;
        let dir = self.root.join("reference").join(id);
        let files = reference(&common::fixture(fixture), &dir);
        (dir, files)
    }

    fn initialize_params(&self) -> Value {
        json!({
            "protocolVersion": "1.0",
            "clientInfo": {"name": "editor-server test", "version": "0"},
            "workspaceFolder": self.root,
            "infobases": [
                {"name": "ep", "rowsDir": self.rows("ep"), "platform": "8.3.27"},
                {"name": "mf", "rowsDir": self.rows("mf"), "platform": "8.3.27"},
            ],
        })
    }
}

/// A running server and the notifications it sent.
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: i64,
    notifications: Vec<Value>,
}

impl Server {
    fn start(corpus: &Corpus) -> Self {
        let mut command = Command::new(BIN);
        command.args(["serve", "--stdio"]);
        Self::spawn(corpus, command)
    }

    fn agent(corpus: &Corpus, source: &Path, target: &Path) -> Self {
        Self::agent_with_id(corpus, source, target, "demo")
    }

    fn agent_with_id(corpus: &Corpus, source: &Path, target: &Path, database: &str) -> Self {
        let mut command = Command::new(BIN);
        command
            .args(["agent", "--stdio", "--settings"])
            .arg(&corpus.settings)
            .args(["--database", database, "--source-root"])
            .arg(source)
            .arg("--export-root")
            .arg(target);
        Self::spawn(corpus, command)
    }

    fn spawn(corpus: &Corpus, mut command: Command) -> Self {
        let mut child = command
            .current_dir(&corpus.root)
            .env("IBCMD_RS_CONFIG", &corpus.settings)
            .env_remove("IBCMD_RS_PLATFORM")
            .env_remove("IBCMD_DB_PSW")
            .env_remove("IBCMD_EDITOR_TEST_PASSWORD")
            .env("TMPDIR", &corpus.root)
            .env("TEMP", &corpus.root)
            .env("TMP", &corpus.root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start ibcmd-rs session");
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            next_id: 0,
            notifications: Vec::new(),
        }
    }

    fn write_raw(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        stdin.write_all(bytes).unwrap();
        stdin.flush().unwrap();
    }

    fn frame(message: &Value) -> Vec<u8> {
        let body = serde_json::to_vec(message).unwrap();
        let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        frame.extend(body);
        frame
    }

    fn read_message(&mut self) -> Value {
        let mut length = None;
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "the server closed its output"
            );
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            let (name, value) = line.split_once(':').unwrap();
            if name.eq_ignore_ascii_case("Content-Length") {
                length = Some(value.trim().parse::<usize>().unwrap());
            }
        }
        let mut body = vec![0; length.expect("Content-Length")];
        self.stdout.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    /// Reads until the response to `id`, keeping the notifications.
    fn response(&mut self, id: &Value) -> Value {
        loop {
            let message = self.read_message();
            if message.get("id") == Some(id) && message.get("method").is_none() {
                return message;
            }
            assert!(message.get("method").is_some(), "unexpected {message}");
            self.notifications.push(message);
        }
    }

    fn send(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = json!(self.next_id);
        let frame =
            Self::frame(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        self.write_raw(&frame);
        id
    }

    /// The whole response.
    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        let response = self.response(&id);
        assert_eq!(response["jsonrpc"], "2.0");
        response
    }

    /// The result, which must be there.
    fn ok(&mut self, method: &str, params: Value) -> Value {
        let response = self.call(method, params);
        assert!(
            response.get("error").is_none(),
            "{method} failed: {}",
            response["error"]
        );
        response["result"].clone()
    }

    /// The error code of a call that must fail.
    fn error(&mut self, method: &str, params: Value) -> i64 {
        let response = self.call(method, params);
        response["error"]["code"]
            .as_i64()
            .unwrap_or_else(|| panic!("{method} did not fail: {response}"))
    }

    fn notify(&mut self, method: &str, params: Value) {
        let frame = Self::frame(&json!({"jsonrpc": "2.0", "method": method, "params": params}));
        self.write_raw(&frame);
    }

    /// Sends `exit` (or closes stdin) and waits for the exit code.
    fn finish(mut self, exit: bool) -> i32 {
        if exit {
            self.notify("exit", Value::Null);
        }
        drop(self.stdin.take());
        self.child.wait().unwrap().code().unwrap()
    }
}

#[test]
fn agent_persistent_operations_are_bound_and_match_the_cli() {
    use ibcmd_rs::server::rpc::codes;
    use std::time::Instant;
    let corpus = Corpus::new("agent-bound");
    let (source, expected) = corpus.reference("demo");
    let target = corpus.root.join("agent-export");
    fs::create_dir(&target).unwrap();
    let mut server = Server::agent(&corpus, &source, &target);
    assert_eq!(
        server.error("initialize", json!({"protocolVersion":"1.5"})),
        codes::INCOMPATIBLE_PROTOCOL
    );
    assert_eq!(
        server.error(
            "initialize",
            json!({"protocolVersion":"1.0","settingsFile":"other.toml"})
        ),
        codes::INVALID_PARAMS
    );
    let initialized = server.ok("initialize", json!({"protocolVersion":"1.0"}));
    assert_eq!(initialized["infobase"], "demo");
    assert_eq!(initialized["databaseWriteEnabled"], false);
    let list = server.ok("infobases/list", json!({}));
    assert_eq!(list["infobases"].as_array().unwrap().len(), 1);
    assert_eq!(
        server.error("infobases/connect", json!({"database":"other"})),
        codes::INVALID_PARAMS
    );
    assert_eq!(
        server.error("tree/children", json!({"infobase":"other"})),
        codes::INVALID_PARAMS
    );
    assert_eq!(
        server.error("objects/status", json!({"sourceDir":"outside"})),
        codes::INVALID_PARAMS
    );
    assert_eq!(
        server.error(
            "objects/export",
            json!({"objects":["Configuration"],"targetDir":"outside"})
        ),
        codes::INVALID_PARAMS
    );
    assert_eq!(
        server.error(
            "objects/import",
            json!({"objects":["Configuration"],"confirm":true})
        ),
        codes::CONFIRMATION_REQUIRED
    );
    assert_eq!(
        server.error("config/apply/prepare", json!({})),
        codes::NOT_SUPPORTED_OFFLINE
    );
    assert_eq!(
        server.error("command/execute", json!({})),
        codes::METHOD_NOT_FOUND
    );
    let start = Instant::now();
    let cold = server.ok("tree/children", json!({}));
    let cold_elapsed = start.elapsed();
    let start = Instant::now();
    for _ in 0..5 {
        assert_eq!(server.ok("tree/children", json!({})), cold);
    }
    let warm_elapsed = start.elapsed();
    let start = Instant::now();
    for _ in 0..5 {
        let mut fresh = Server::agent(&corpus, &source, &target);
        fresh.ok("initialize", json!({"protocolVersion":"1.0"}));
        assert_eq!(fresh.ok("tree/children", json!({})), cold);
        fresh.ok("shutdown", json!({}));
        assert_eq!(fresh.finish(true), 0);
    }
    let fresh_elapsed = start.elapsed();
    eprintln!(
        "agent first tree: {cold_elapsed:?}; five repeated trees: {warm_elapsed:?}; five fresh sessions: {fresh_elapsed:?}"
    );
    let status = server.ok("objects/status", json!({"objects":["Configuration"]}));
    assert!(status["objects"].is_array());
    let result = server.ok("objects/export", json!({"objects":["Configuration"]}));
    assert_eq!(result["objects"].as_array().unwrap().len(), 1);
    let actual = fs::read(target.join("Configuration.xml")).unwrap();
    assert_eq!(actual, expected["Configuration.xml"]);
    let read = server.ok("source/read", json!({"path":"Configuration.xml"}));
    assert_eq!(content(&read), expected["Configuration.xml"]);
    assert_eq!(
        server.error("source/read", json!({"path":"../ibcmd-rs.toml"})),
        codes::INVALID_PARAMS
    );
    assert_eq!(
        server.error(
            "objects/status",
            json!({"objects":["Catalog.Invalid/Name"]})
        ),
        codes::INVALID_PARAMS
    );
    // Two independent plans can follow direct exports without clearing the
    // bound root or overwriting earlier results.
    let first = server.ok("objects/exportPlan", json!({"objects":["Configuration"]}));
    let second = server.ok("objects/exportPlan", json!({"objects":["Configuration"]}));
    let a = PathBuf::from(first["stagingDir"].as_str().unwrap());
    let b = PathBuf::from(second["stagingDir"].as_str().unwrap());
    let canonical_target = fs::canonicalize(&target).unwrap();
    assert_ne!(a, b);
    assert_eq!(a.parent().unwrap(), canonical_target);
    assert_eq!(b.parent().unwrap(), canonical_target);
    assert_eq!(common::files(&a), common::files(&b));
    assert_eq!(
        fs::read(a.join("Configuration.xml")).unwrap(),
        expected["Configuration.xml"]
    );
    fs::remove_dir_all(a).unwrap();
    fs::remove_dir_all(b).unwrap();
    let groups = server.ok("tree/children", json!({"node":"Configuration"}));
    let group = groups["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["nodeType"] == "group" && node["hasChildren"] == true)
        .unwrap();
    let group_plan = server.ok("objects/exportPlan", json!({"objects":[group["id"]]}));
    assert!(!group_plan["objects"].as_array().unwrap().is_empty());
    let group_stage = PathBuf::from(group_plan["stagingDir"].as_str().unwrap());
    assert_eq!(group_stage.parent().unwrap(), canonical_target);
    fs::remove_dir_all(group_stage).unwrap();
    let before = fs::read_dir(&target).unwrap().count();
    assert!(
        server
            .call(
                "objects/exportPlan",
                json!({"objects":["Catalog.MissingAgentFixtureObject"]})
            )
            .get("error")
            .is_some()
    );
    assert_eq!(fs::read_dir(&target).unwrap().count(), before);
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

#[test]
fn agent_sql_policy_rejects_unapproved_requests_before_database_access() {
    use ibcmd_rs::server::rpc::codes;
    let corpus = Corpus::new("agent-sql-admission");
    let source = corpus.root.join("src");
    let target = corpus.root.join("export");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&target).unwrap();
    for write in [false, true] {
        fs::write(&corpus.settings,format!("[[database]]\nserver='sql01'\nname='demo'\nplatform='8.3.27'\nagent-write={write}\n[[database]]\nserver='sql02'\nname='other'\nplatform='8.3.27'\n")).unwrap();
        let mut server = Server::agent_with_id(&corpus, &source, &target, "sql01/demo");
        assert_eq!(
            server.ok("initialize", json!({"protocolVersion":"1.0"}))["databaseWriteEnabled"],
            write
        );
        assert_eq!(
            server.error("infobases/connect", json!({"infobase":"sql02/other"})),
            codes::INVALID_PARAMS
        );
        assert_eq!(
            server.error("infobases/connect", json!({"password":"not accepted"})),
            codes::INVALID_PARAMS
        );
        assert_eq!(
            server.error(
                "objects/import",
                json!({"objects":["Configuration"],"verify":false,"confirm":true})
            ),
            codes::INVALID_PARAMS
        );
        assert_eq!(
            server.error("config/apply", json!({"mode":"exclusive"})),
            codes::CONFIRMATION_REQUIRED
        );
        assert_eq!(
            server.error("config/apply", json!({"mode":"exclusive","confirm":true})),
            if write {
                codes::INVALID_PARAMS
            } else {
                codes::CONFIRMATION_REQUIRED
            }
        );
        assert_eq!(
            server.ok("infobases/list", json!({}))["infobases"][0]["connected"],
            false
        );
        server.ok("shutdown", json!({}));
        assert_eq!(server.finish(true), 0);
    }
}

#[test]
fn agent_rejects_overlapping_roots_at_launch() {
    let corpus = Corpus::new("agent-overlap");
    let (source, _) = corpus.reference("demo");
    let target = source.join("nested-output");
    fs::create_dir(&target).unwrap();
    let result = Command::new(BIN)
        .args(["agent", "--stdio", "--settings"])
        .arg(&corpus.settings)
        .args(["--database", "demo", "--source-root"])
        .arg(&source)
        .arg("--export-root")
        .arg(&target)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("agent roots must be disjoint"));
    assert_eq!(fs::read_dir(target).unwrap().count(), 0);
}

#[test]
fn agent_refuses_hard_link_in_export_tree() {
    let corpus = Corpus::new("agent-hard-link");
    let (source, _) = corpus.reference("demo");
    let target = corpus.root.join("export");
    fs::create_dir(&target).unwrap();
    let marker = corpus.root.join("marker");
    fs::write(&marker, b"marker").unwrap();
    fs::hard_link(&marker, target.join("marker")).unwrap();
    let mut server = Server::agent(&corpus, &source, &target);
    server.ok("initialize", json!({"protocolVersion":"1.0"}));
    assert_eq!(
        server.error("objects/export", json!({"objects":["Configuration"]})),
        ibcmd_rs::server::rpc::codes::OPERATION_FAILED
    );
    assert_eq!(fs::read(&marker).unwrap(), b"marker");
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

#[test]
fn agent_cancels_queued_request_without_interrupting_session() {
    let corpus = Corpus::new("agent-cancel");
    let (source, _) = corpus.reference("demo");
    let target = corpus.root.join("export");
    fs::create_dir(&target).unwrap();
    let mut server = Server::agent(&corpus, &source, &target);
    server.ok("initialize", json!({"protocolVersion":"1.0"}));
    let mut frames = Server::frame(
        &json!({"jsonrpc":"2.0","id":100,"method":"objects/export","params":{"objects":["Configuration"]}}),
    );
    frames.extend(Server::frame(
        &json!({"jsonrpc":"2.0","id":101,"method":"tree/children","params":{}}),
    ));
    frames.extend(Server::frame(
        &json!({"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":101}}),
    ));
    server.write_raw(&frames);
    assert!(server.response(&json!(100)).get("result").is_some());
    assert_eq!(
        server.response(&json!(101))["error"]["code"],
        ibcmd_rs::server::rpc::codes::REQUEST_CANCELLED
    );
    assert!(server.ok("tree/children", json!({}))["nodes"].is_array());
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

#[cfg(unix)]
#[test]
fn agent_refuses_links_in_bound_export_tree() {
    let corpus = Corpus::new("agent-link");
    let (source, _) = corpus.reference("demo");
    let target = corpus.root.join("agent-export");
    fs::create_dir(&target).unwrap();
    let outside = corpus.root.join("outside.xml");
    fs::write(&outside, b"untouched").unwrap();
    std::os::unix::fs::symlink(&outside, target.join("Configuration.xml")).unwrap();
    let mut server = Server::agent(&corpus, &source, &target);
    server.ok("initialize", json!({"protocolVersion":"1.0"}));
    assert_eq!(
        server.error("objects/export", json!({"objects":["Configuration"]})),
        ibcmd_rs::server::rpc::codes::OPERATION_FAILED
    );
    assert_eq!(fs::read(&outside).unwrap(), b"untouched");
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

/// Every object node of the tree, depth first: (full name, descriptor path).
fn walk(server: &mut Server, infobase: &str) -> Vec<(String, String)> {
    let mut objects = Vec::new();
    let mut pending = vec![Value::Null];
    while let Some(node) = pending.pop() {
        let result = server.ok("tree/children", json!({"infobase": infobase, "node": node}));
        for child in result["nodes"].as_array().unwrap() {
            if child["nodeType"] != "group" {
                objects.push((
                    child["fullName"].as_str().unwrap().to_string(),
                    child["path"].as_str().unwrap().to_string(),
                ));
            }
            if child["hasChildren"] == true {
                pending.push(child["id"].clone());
            }
        }
    }
    objects
}

/// The descriptor files of a full export: `Configuration.xml` and every
/// `<Collection>/<Name>.xml` (and deeper `.../<Collection>/<Name>.xml`).
fn descriptors(files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
    let mut paths = files
        .keys()
        .filter(|path| {
            let parts = path.split('/').collect::<Vec<_>>();
            path.ends_with(".xml")
                && (parts.len() == 1 && parts[0] == "Configuration.xml"
                    || parts.len() % 2 == 0
                        && !parts.contains(&"Ext")
                        && !path.ends_with("/Ext/Form.xml"))
        })
        .cloned()
        .collect::<Vec<_>>();
    paths.sort();
    paths
}

fn content(result: &Value) -> Vec<u8> {
    let text = result["content"].as_str().unwrap();
    match result["encoding"].as_str().unwrap() {
        "utf-8" => text.as_bytes().to_vec(),
        "base64" => decode_base64(text),
        other => panic!("unknown encoding {other}"),
    }
}

fn decode_base64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in text.bytes().filter(|byte| *byte != b'=') {
        buffer = (buffer << 6) | ALPHABET.iter().position(|c| *c == byte).unwrap() as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

#[test]
fn serve_speaks_the_protocol_and_its_lifecycle() {
    // The VS Code tests read this corpus's rows after the run.
    let corpus = Corpus::kept("protocol");
    let mut server = Server::start(&corpus);

    // Before initialize, and with a protocol of another major.
    assert_eq!(server.error("infobases/list", json!({})), -32002);
    assert_eq!(server.error("initialize", json!({})), -32602);
    let refused = server.call("initialize", json!({"protocolVersion": "2.0"}));
    assert_eq!(refused["error"]["code"], -32010);
    assert_eq!(refused["error"]["data"]["serverProtocolVersion"], "1.5");
    assert_eq!(
        server.error("initialize", json!({"protocolVersion": "1.6"})),
        -32010
    );

    let initialized = server.ok("initialize", corpus.initialize_params());
    assert_eq!(initialized["protocolVersion"], "1.5");
    assert_eq!(initialized["serverInfo"]["name"], "ibcmd-rs");
    assert_eq!(
        initialized["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    let methods = initialized["capabilities"]["methods"].as_array().unwrap();
    for method in [
        "infobases/list",
        "tree/children",
        "objects/status",
        "objects/export",
        "objects/exportPlan",
        "objects/import",
        "source/read",
        "config/pending",
    ] {
        assert!(methods.contains(&json!(method)), "{method}");
    }
    assert_eq!(
        initialized["settingsFiles"],
        json!([corpus.settings.display().to_string()])
    );
    assert_eq!(
        server.error("initialize", corpus.initialize_params()),
        -32600
    );

    // The settings' infobases first, then the editor's.
    let list = server.ok("infobases/list", json!({}));
    let infobases = list["infobases"].as_array().unwrap();
    let ids = infobases
        .iter()
        .map(|entry| entry["id"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, ["demo", "sql01/bsp_*", "ep", "mf"]);
    assert_eq!(infobases[0]["source"], "rows-dir");
    assert_eq!(
        infobases[0]["rowsDir"],
        json!(corpus.root.join("rows/demo").display().to_string())
    );
    assert_eq!(infobases[0]["xmlVersion"], "2.20");
    assert!(
        infobases[0]["origin"]
            .as_str()
            .unwrap()
            .ends_with("ibcmd-rs.toml:5")
    );
    assert_eq!(infobases[1]["source"], "mssql");
    assert_eq!(infobases[1]["mask"], true);
    assert_eq!(infobases[2]["origin"], "initialize");
    assert_eq!(infobases[2]["connected"], false);

    // The errors of the protocol.
    assert_eq!(server.error("no/such", json!({})), -32601);
    assert_eq!(
        server.error("tree/children", json!({"infobase": "nope"})),
        -32011
    );
    assert_eq!(server.error("tree/children", json!({})), -32602);
    // A mask names no database until connect says which.
    assert_eq!(
        server.error("tree/children", json!({"infobase": "sql01/bsp_*"})),
        -32602
    );
    assert_eq!(
        server.error(
            "tree/children",
            json!({"infobase": "demo", "node": "Catalog.Нет"})
        ),
        -32012
    );
    server.write_raw(b"Content-Length: 9\r\n\r\nnot json!");
    assert_eq!(server.response(&Value::Null)["error"]["code"], -32700);

    // A rows folder holds no ConfigSave and is never written.
    // The password arrives in memory and goes nowhere: not into the
    // answer, not into a notification.
    let connected = server.ok(
        "infobases/connect",
        json!({"infobase": "ep", "user": "reader", "password": "pa55-in-memory"}),
    );
    assert!(!connected.to_string().contains("pa55-in-memory"));
    assert!(
        server
            .notifications
            .iter()
            .all(|message| !message.to_string().contains("pa55-in-memory"))
    );
    assert_eq!(connected["source"], "rows-dir");
    assert_eq!(connected["configuration"]["nodeType"], "configuration");
    assert_eq!(
        server.error("config/pending", json!({"infobase": "ep"})),
        -32013
    );
    assert_eq!(
        server.error(
            "objects/import",
            json!({"infobase": "ep", "sourceDir": corpus.root, "objects": ["Configuration"], "confirm": true})
        ),
        -32013
    );
    let list = server.ok("infobases/list", json!({}));
    assert_eq!(list["infobases"][2]["connected"], true);

    assert_eq!(server.ok("shutdown", Value::Null), Value::Null);
    assert_eq!(server.error("infobases/list", json!({})), -32600);
    assert_eq!(server.finish(true), 0, "exit after shutdown");

    // The end of stdin without shutdown ends the server with 1.
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());
    assert_eq!(server.finish(false), 1);
}

#[test]
fn windows_auth_rejects_supplied_credentials_before_user_normalization() {
    let corpus = Corpus::new("windows-auth");
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());
    for credentials in [
        json!({"user": ""}),
        json!({"user": " \t "}),
        json!({"user": "reader"}),
        json!({"password": ""}),
        json!({"password": "synthetic-test-password"}),
    ] {
        let mut params = credentials;
        params["infobase"] = json!("ep");
        params["auth"] = json!("windows");
        let response = server.call("infobases/connect", params);
        assert_eq!(response["error"]["code"], -32602);
        assert_eq!(
            response["error"]["message"],
            "Windows authentication does not accept user or password"
        );
    }
    // Rows fixtures verify the protocol contract, not a live Windows/SQL login.
    for params in [
        json!({"infobase": "ep", "auth": "windows"}),
        json!({"infobase": "ep", "user": " "}),
        json!({"infobase": "ep", "auth": "sql", "user": "reader"}),
    ] {
        server.ok("infobases/connect", params);
    }
    assert_eq!(
        server.error(
            "infobases/connect",
            json!({"infobase": "ep", "auth": "sql", "user": " "})
        ),
        -32602
    );
    server.ok("shutdown", Value::Null);
    assert_eq!(server.finish(true), 0);
}

#[test]
fn invalid_rpc_envelopes_do_not_dispatch_operations() {
    let corpus = Corpus::new("invalid-envelopes");
    let mut server = Server::start(&corpus);
    for message in [
        json!({"id": 1, "method": "initialize", "params": corpus.initialize_params()}),
        json!({"jsonrpc": "1.0", "id": 1, "method": "initialize", "params": corpus.initialize_params()}),
        json!({"jsonrpc": "2.0", "id": true, "method": "initialize", "params": corpus.initialize_params()}),
        json!({"jsonrpc": "2.0", "id": {}, "method": "initialize", "params": corpus.initialize_params()}),
        json!({"jsonrpc": "2.0", "id": [], "method": "initialize", "params": corpus.initialize_params()}),
    ] {
        server.write_raw(&Server::frame(&message));
        let response = server.read_message();
        assert_eq!(response["error"]["code"], -32600, "{response}");
    }
    server.ok("initialize", corpus.initialize_params());
    // An invalid exit notification must not terminate the server.
    server.write_raw(&Server::frame(&json!({"method": "exit"})));
    let rejected = server.read_message();
    assert_eq!(rejected["error"]["code"], -32600);
    assert!(rejected["id"].is_null());
    server.ok("infobases/list", Value::Null);
    server.ok("shutdown", Value::Null);
    assert_eq!(server.finish(true), 0);
}

#[test]
fn serve_exports_objects_as_the_command_line_does() {
    // The VS Code tests read this corpus's rows and references after the run.
    let corpus = Corpus::kept("export");
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());
    for (id, _) in FIXTURES {
        let (_, expected) = corpus.reference(id);

        // The tree names every object a full export writes a descriptor of.
        let objects = walk(&mut server, id);
        let mut paths = objects
            .iter()
            .map(|(_, path)| path.clone())
            .collect::<Vec<_>>();
        paths.sort();
        assert_eq!(paths, descriptors(&expected), "{id}: the tree");
        let names = objects
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();
        assert_eq!(names[0], "Configuration");

        // All objects exported into an empty folder are the full export.
        let target = corpus.root.join("server").join(id);
        let result = server.ok(
            "objects/export",
            json!({"infobase": id, "objects": names, "targetDir": target}),
        );
        assert_eq!(result["objects"].as_array().unwrap().len(), names.len());
        let exported = common::files(&target);
        assert_eq!(
            exported.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>(),
            "{id}: the exported files"
        );
        for (path, bytes) in &expected {
            assert!(exported[path] == *bytes, "{id}: {path} differs");
        }
        // Progress was reported for the request.
        assert!(server.notifications.iter().any(|message| {
            message["method"] == "progress" && message["params"]["message"] == "Configuration"
        }));

        // The selective export of the command line writes the same files.
        let cli = corpus.root.join("cli").join(id);
        let mut command = Command::new(BIN);
        command
            .arg("mssql-dump-config")
            .arg("--rows-dir")
            .arg(corpus.rows(id))
            .args([
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--platform",
                "8.3.27",
                "-o",
            ])
            .arg(&cli);
        for name in &names {
            command.args(["--object", name]);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mut from_cli = common::files(&cli);
        assert!(from_cli.remove("manifest.json").is_some());
        assert!(from_cli == exported, "{id}: mssql-dump-config --object");

        // Every file reads back as the export writes it, nothing written.
        for (path, bytes) in &expected {
            let read = server.ok("source/read", json!({"infobase": id, "path": path}));
            assert_eq!(read["exists"], true, "{id}: {path}");
            assert_eq!(read["path"], json!(path));
            // Состав файлов принадлежит той же выгрузке, что и прочитанные байты.
            let files = read["files"].as_array().expect("состав файлов объекта");
            assert!(files.contains(&json!(path)));
            for file in files {
                assert!(expected.contains_key(file.as_str().unwrap()));
            }
            assert!(content(&read) == *bytes, "{id}: source/read {path}");
        }
        let missing = server.ok(
            "source/read",
            json!({"infobase": id, "path": "Ext/NoSuchModule.bsl"}),
        );
        assert_eq!(missing["exists"], false);
        assert_eq!(missing["object"], "Configuration");
        assert_eq!(
            server.error(
                "source/read",
                json!({"infobase": id, "path": "../Configuration.xml"})
            ),
            -32602
        );
    }

    // One object alone, into a folder that holds others: only its files.
    let target = corpus.root.join("server").join("ep");
    fs::write(target.join("README.md"), "not an object").unwrap();
    let constant = walk(&mut server, "ep")
        .into_iter()
        .find(|(name, _)| name.starts_with("Constant."))
        .unwrap();
    fs::remove_file(target.join(&constant.1)).unwrap();
    let result = server.ok(
        "objects/export",
        json!({"infobase": "ep", "objects": [constant.0], "targetDir": target}),
    );
    assert_eq!(result["objects"][0]["written"], json!([constant.1]));
    assert_eq!(result["objects"][0]["unchanged"], 0);
    assert_eq!(
        fs::read_to_string(target.join("README.md")).unwrap(),
        "not an object"
    );

    assert_eq!(server.ok("shutdown", Value::Null), Value::Null);
    assert_eq!(server.finish(true), 0);
}

#[test]
fn serve_compares_a_source_folder_with_the_base() {
    let corpus = Corpus::new("status");
    let (reference, expected) = corpus.reference("demo");
    let folder = corpus.root.join("work");
    for (path, bytes) in &expected {
        let target = folder.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());

    let status = |server: &mut Server, objects: Option<Vec<&str>>| -> BTreeMap<String, Value> {
        let mut params = json!({"infobase": "demo", "sourceDir": folder});
        if let Some(objects) = objects {
            params["objects"] = json!(objects);
        }
        server.ok("objects/status", params)["objects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|object| {
                (
                    object["object"].as_str().unwrap().to_string(),
                    object.clone(),
                )
            })
            .collect()
    };

    // An export of the base is the base.
    let all = status(&mut server, None);
    assert_eq!(all.len(), 4, "{all:?}");
    assert!(
        all.values().all(|object| object["status"] == "same"),
        "{all:?}"
    );

    // A module edited, a form file gone, a file added, an object only in
    // the folder, an object not exported.
    let forms = expected
        .keys()
        .filter(|path| {
            path.starts_with("CommonForms/")
                && path.ends_with(".xml")
                && path.matches('/').count() == 1
        })
        .cloned()
        .collect::<Vec<_>>();
    let edited = forms[0].trim_end_matches(".xml").to_string();
    let module = format!("{edited}/Ext/Form/Module.bsl");
    fs::write(folder.join(&module), "// edited\r\n").unwrap();
    fs::remove_file(folder.join(format!("{edited}/Ext/Form.xml"))).unwrap();
    fs::write(folder.join(format!("{edited}/Ext/Extra.txt")), "extra").unwrap();
    fs::create_dir_all(folder.join("Catalogs")).unwrap();
    fs::write(folder.join("Catalogs/ТолькоВПапке.xml"), "<x/>").unwrap();
    let other = forms[1].trim_end_matches(".xml").to_string();
    fs::remove_file(folder.join(&forms[1])).unwrap();
    fs::remove_dir_all(folder.join(&other)).unwrap();
    // Outside every object: never reported, never touched.
    fs::create_dir_all(folder.join(".git")).unwrap();
    fs::write(folder.join(".git/HEAD"), "ref").unwrap();

    let edited_name = format!("CommonForm.{}", edited.trim_start_matches("CommonForms/"));
    let other_name = format!("CommonForm.{}", other.trim_start_matches("CommonForms/"));
    let all = status(&mut server, None);
    assert_eq!(all["Configuration"]["status"], "same");
    let changed = &all[&edited_name];
    assert_eq!(changed["status"], "modified");
    assert_eq!(changed["changed"], json!([module]));
    assert_eq!(
        changed["baseOnly"],
        json!([format!("{edited}/Ext/Form.xml")])
    );
    assert_eq!(
        changed["localOnly"],
        json!([format!("{edited}/Ext/Extra.txt")])
    );
    assert_eq!(all[&other_name]["status"], "notExported");
    assert_eq!(all["Catalog.ТолькоВПапке"]["status"], "notInBase");
    assert_eq!(
        all["Catalog.ТолькоВПапке"]["localOnly"],
        json!(["Catalogs/ТолькоВПапке.xml"])
    );

    // Asked by name: only those, an unknown one only in the folder too.
    let some = status(
        &mut server,
        Some(vec![&edited_name, "Catalog.ТолькоВПапке"]),
    );
    assert_eq!(some.len(), 2);
    assert_eq!(some[&edited_name]["status"], "modified");
    assert_eq!(some["Catalog.ТолькоВПапке"]["status"], "notInBase");
    // What is no object name at all is refused.
    assert_eq!(
        server.error(
            "objects/status",
            json!({"infobase": "demo", "sourceDir": folder, "objects": ["Нечто"]})
        ),
        -32012
    );

    // The command line answers the same.
    let output = Command::new(BIN)
        .args(["objects", "status", "--platform", "8.3.27", "--rows-dir"])
        .arg(corpus.rows("demo"))
        .arg("--source-dir")
        .arg(&folder)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let from_cli: Value = serde_json::from_slice(&output.stdout).unwrap();
    let from_cli = from_cli["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|object| {
            (
                object["object"].as_str().unwrap().to_string(),
                object.clone(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    assert_eq!(from_cli, all);

    // Exporting the two objects restores them; nothing else changes.
    let result = server.ok(
        "objects/export",
        json!({"infobase": "demo", "objects": [edited_name, other_name], "targetDir": folder}),
    );
    assert_eq!(
        result["objects"][0]["removed"],
        json!([format!("{edited}/Ext/Extra.txt")])
    );
    let all = status(&mut server, None);
    for (name, object) in &all {
        if name == "Catalog.ТолькоВПапке" {
            assert_eq!(object["status"], "notInBase");
        } else {
            assert_eq!(object["status"], "same", "{name}: {object}");
        }
    }
    assert_eq!(fs::read_to_string(folder.join(".git/HEAD")).unwrap(), "ref");
    fs::remove_dir_all(folder.join(".git")).unwrap();
    fs::remove_dir_all(folder.join("Catalogs")).unwrap();
    let mut restored = common::files(&folder);
    let mut full = common::files(&reference);
    restored.remove("ConfigDumpInfo.xml");
    full.remove("ConfigDumpInfo.xml");
    assert!(restored == full, "the folder is the export again");

    // The tree on the command line is the server's.
    let output = Command::new(BIN)
        .args([
            "objects",
            "tree",
            "--platform",
            "8.3.27",
            "--node",
            "Configuration",
            "--rows-dir",
        ])
        .arg(corpus.rows("demo"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let from_cli: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        from_cli,
        server.ok(
            "tree/children",
            json!({"infobase": "demo", "node": "Configuration"})
        )
    );

    assert_eq!(server.ok("shutdown", Value::Null), Value::Null);
    assert_eq!(server.finish(true), 0);
}

#[test]
fn serve_cancels_a_request_that_waits() {
    let corpus = Corpus::new("cancel");
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());
    let folder = corpus.root.join("work");
    fs::create_dir_all(&folder).unwrap();
    // Whole-configuration comparisons, then an export and its cancellation
    // in the same write: the export is still queued behind the comparisons
    // (each one exports a configuration) when the reader takes the
    // cancellation a few microseconds later.
    let mut frames = Vec::new();
    for (id, method, params) in [
        (
            1001,
            "objects/status",
            json!({"infobase": "ep", "sourceDir": folder}),
        ),
        (
            1003,
            "objects/status",
            json!({"infobase": "mf", "sourceDir": folder}),
        ),
        (
            1004,
            "objects/status",
            json!({"infobase": "demo", "sourceDir": folder}),
        ),
        (
            1002,
            "objects/export",
            json!({"infobase": "ep", "objects": ["Configuration"], "targetDir": folder}),
        ),
    ] {
        frames.extend(Server::frame(
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        ));
    }
    frames.extend(Server::frame(
        &json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": 1002}}),
    ));
    // A cancellation of an unknown request is ignored.
    frames.extend(Server::frame(
        &json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": 4242}}),
    ));
    server.write_raw(&frames);
    for id in [1001, 1003, 1004] {
        let status = server.response(&json!(id));
        assert!(status.get("result").is_some(), "{status}");
    }
    let export = server.response(&json!(1002));
    assert_eq!(export["error"]["code"], -32800, "{export}");
    assert!(!folder.join("Configuration.xml").exists());
    // The server goes on serving.
    let result = server.ok(
        "objects/export",
        json!({"infobase": "ep", "objects": ["Configuration"], "targetDir": folder}),
    );
    assert!(
        !result["objects"][0]["written"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(server.ok("shutdown", Value::Null), Value::Null);
    assert_eq!(server.finish(true), 0);
}

/// Rewrites one stored row of a rows folder: inflated, edited, deflated
/// again (raw deflate, as the table stores it).
fn edit_row(rows: &Path, row: &str, edit: impl FnOnce(String) -> String) {
    let path = rows.join(format!("{row}__part0.bin"));
    let packed = fs::read(&path).unwrap();
    let mut text = String::new();
    flate2::read::DeflateDecoder::new(&packed[..])
        .read_to_string(&mut text)
        .unwrap();
    let text = edit(text);
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(text.as_bytes()).unwrap();
    fs::write(&path, encoder.finish().unwrap()).unwrap();
}

#[test]
fn serve_rereads_an_object_when_versions_changes() {
    let corpus = Corpus::new("versions");
    let (reference, _) = corpus.reference("demo");
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());

    let forms = server.ok(
        "tree/children",
        json!({"infobase": "demo", "node": "Configuration/CommonForms"}),
    );
    let form = forms["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["label"] == "ФормаСлева")
        .unwrap()
        .clone();
    let uuid = form["uuid"].as_str().unwrap().to_string();
    let module = "CommonForms/ФормаСлева/Ext/Form/Module.bsl";
    let read =
        |server: &mut Server| server.ok("source/read", json!({"infobase": "demo", "path": module}));
    let before = read(&mut server);
    assert!(
        String::from_utf8(content(&before))
            .unwrap()
            .contains("Номер = 1;")
    );

    // The form's body row changes and `versions` does not: the server
    // answers from what it read, as `versions` is its consistency signal
    // (the platform writes a new version for every row it writes).
    let body = format!("{uuid}.0");
    edit_row(&corpus.rows("demo"), &body, |text| {
        assert!(text.contains("Номер = 1;"));
        text.replace("Номер = 1;", "Номер = 2;")
    });
    assert_eq!(read(&mut server), before);

    // A new version of the row: the inventory and the exported files are
    // read anew.
    edit_row(&corpus.rows("demo"), "versions", |text| {
        let key = format!("\"{body}\",");
        let at = text.find(&key).unwrap() + key.len();
        let mut text = text;
        text.replace_range(at..at + 36, "0f0f0f0f-0000-4000-8000-000000000001");
        text
    });
    let after = read(&mut server);
    assert!(
        String::from_utf8(content(&after))
            .unwrap()
            .contains("Номер = 2;")
    );
    assert_ne!(after["version"], before["version"]);
    let status = server.ok(
        "objects/status",
        json!({"infobase": "demo", "sourceDir": reference, "objects": [form["fullName"]]}),
    );
    assert_eq!(status["objects"][0]["status"], "modified");
    assert_eq!(status["objects"][0]["changed"], json!([module]));
    // Nothing else changed.
    let configuration = server.ok(
        "objects/status",
        json!({"infobase": "demo", "sourceDir": reference, "objects": ["Configuration"]}),
    );
    assert_eq!(configuration["objects"][0]["status"], "same");

    assert_eq!(server.ok("shutdown", Value::Null), Value::Null);
    assert_eq!(server.finish(true), 0);
}

#[cfg(unix)]
fn file_import_corpus(tag: &str) -> (Corpus, PathBuf, PathBuf) {
    let corpus = Corpus::new(tag);
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase");
    let db = corpus.root.join("file-db");
    fs::create_dir_all(&db).unwrap();
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(fs::File::open(fixtures.join("tiny.1CD.gz")).unwrap())
        .read_to_end(&mut bytes)
        .unwrap();
    fs::write(db.join("1Cv8.1CD"), bytes).unwrap();
    fs::write(
        &corpus.settings,
        "[[database]]\nname='demo'\nplatform='8.5.1'\ndb-path='file-db'\n",
    )
    .unwrap();
    let tree = corpus.root.join("file-source");
    for (path, bytes) in common::files(&fixtures.join("tiny-xml")) {
        let target = tree.join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    let module = tree.join("CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl");
    let mut bytes = fs::read(&module).unwrap();
    bytes.extend(b"\r\n// RPC selected edit\r\n");
    fs::write(module, bytes).unwrap();
    (corpus, db, tree)
}

#[cfg(unix)]
#[test]
fn agent_file_import_respects_opt_in_and_confirmation() {
    let (corpus, db, tree) = file_import_corpus("agent-file-import");
    let target = corpus.root.join("agent-export");
    fs::create_dir(&target).unwrap();
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let mut readonly = Server::agent(&corpus, &tree, &target);
    assert_eq!(
        readonly.ok("initialize", json!({"protocolVersion":"1.0"}))["databaseWriteEnabled"],
        false
    );
    assert_eq!(
        readonly.error(
            "objects/import/prepare",
            json!({"objects":["CommonModule.ФайловаяБазаПроверка"]})
        ),
        -32015
    );
    readonly.ok("shutdown", json!({}));
    assert_eq!(readonly.finish(true), 0);
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    fs::write(
        &corpus.settings,
        "[[database]]\nname='demo'\nplatform='8.5.1'\ndb-path='file-db'\nagent-write=true\n",
    )
    .unwrap();
    let mut server = Server::agent(&corpus, &tree, &target);
    assert_eq!(
        server.ok("initialize", json!({"protocolVersion":"1.0"}))["databaseWriteEnabled"],
        true
    );
    let prepared = server.ok(
        "objects/import/prepare",
        json!({"objects":["CommonModule.ФайловаяБазаПроверка"]}),
    );
    assert_eq!(prepared["preflight"]["ready"], true);
    assert_eq!(
        server.error("objects/import", json!({"plan":prepared["plan"]})),
        -32015
    );
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    let published = server.ok(
        "objects/import",
        json!({"plan":prepared["plan"],"confirm":true}),
    );
    assert_eq!(published["report"]["backend"], "file-db-partial-configsave");
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);
    assert_eq!(
        server.error(
            "objects/import",
            json!({"plan":prepared["plan"],"confirm":true})
        ),
        -32602
    );
    assert_eq!(server.error("config/apply/prepare", json!({})), -32013);
    assert_eq!(
        server.error("config/apply", json!({"mode":"exclusive","confirm":true})),
        -32013
    );
    assert_eq!(
        server.ok("infobases/list", json!({}))["infobases"][0]["connected"],
        false
    );
    assert!(server.ok("tree/children", json!({}))["nodes"].is_array());
    assert_eq!(
        server.ok("infobases/list", json!({}))["infobases"][0]["connected"],
        true
    );
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}
#[cfg(unix)]
#[test]
fn file_storage_checked_at_prepare_publish_and_pending() {
    let (corpus, db, tree) = file_import_corpus("file-storage-854");
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());
    let select =
        json!({"infobase":"demo","sourceDir":tree,"objects":["CommonModule.ФайловаяБазаПроверка"]});
    let plan = server.ok("objects/import/prepare", select.clone());
    common::empty_854(&db, "ru");
    ibcmd_filedb::open_for_write(&db)
        .unwrap()
        .replace("CONFIG", &[common::storage_version("{{217,0,{80505,0}}}")])
        .unwrap();
    let before = common::files(&db);
    for (method, params) in [
        ("config/pending", json!({"infobase":"demo"})),
        (
            "objects/import",
            json!({"infobase":"demo","sourceDir":tree,"plan":plan["plan"],"confirm":true}),
        ),
        ("objects/import/prepare", select.clone()),
    ] {
        let error = server.call(method, params)["error"].clone();
        assert!(
            error["message"].as_str().unwrap().contains("80505"),
            "{method}: {error}"
        );
        assert!(common::files(&db) == before);
    }
    common::stage_tiny_854(&db);
    let before = common::files(&db);
    let pending = server.ok("config/pending", json!({"infobase":"demo"}));
    assert_eq!(pending["pending"], true);
    let error = server.call("objects/import/prepare", select)["error"].clone();
    assert!(
        error["message"].as_str().unwrap().contains("штатный ibcmd"),
        "{error}"
    );
    assert!(common::files(&db) == before);
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

#[cfg(unix)]
#[test]
fn file_import_rpc_requires_confirmation_and_consumes_one_opaque_plan() {
    let (corpus, db, tree) = file_import_corpus("file-import-confirm");
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());
    let prepared = server.ok(
        "objects/import/prepare",
        json!({"infobase":"demo","sourceDir":tree,"objects":["CommonModule.ФайловаяБазаПроверка"]}),
    );
    assert_eq!(prepared["preflight"]["ready"], true);
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert_eq!(
        server.error(
            "objects/import",
            json!({"infobase":"demo","sourceDir":tree,"plan":prepared["plan"]})
        ),
        -32015
    );
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    let result = server.ok(
        "objects/import",
        json!({"infobase":"demo","sourceDir":tree,"plan":prepared["plan"],"confirm":true}),
    );
    assert_eq!(result["report"]["backend"], "file-db-partial-configsave");
    assert_eq!(fs::read(ibcmd_filedb::backup_file(&db)).unwrap(), before);
    assert_eq!(
        server.error(
            "objects/import",
            json!({"infobase":"demo","sourceDir":tree,"plan":prepared["plan"],"confirm":true})
        ),
        -32602
    );
    server.ok("shutdown", Value::Null);
    assert_eq!(server.finish(true), 0);
}
#[cfg(unix)]
#[test]
fn reconnect_invalidates_file_import_plans_before_writes() {
    let (corpus, db, tree) = file_import_corpus("file-import-reconnect");
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());
    let prepared = server.ok(
        "objects/import/prepare",
        json!({"infobase":"demo","sourceDir":tree,"changed":true}),
    );
    server.ok("infobases/connect", json!({"infobase":"demo"}));
    assert_eq!(
        server.error(
            "objects/import",
            json!({"infobase":"demo","sourceDir":tree,"plan":prepared["plan"],"confirm":true})
        ),
        -32602
    );
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert!(!ibcmd_filedb::backup_file(&db).exists());
    server.ok("shutdown", Value::Null);
    assert_eq!(server.finish(true), 0);
}

#[cfg(unix)]
#[test]
fn cancelled_import_prepare_returns_request_cancelled_without_writes() {
    let (corpus, db, tree) = file_import_corpus("file-import-cancel");
    let before = fs::read(db.join("1Cv8.1CD")).unwrap();
    let mut server = Server::start(&corpus);
    server.ok("initialize", corpus.initialize_params());
    let mut frames = Vec::new();
    // Keep prepare queued while the protocol reader consumes cancellation.
    for id in [3001, 3002] {
        frames.extend(Server::frame(&json!({"jsonrpc":"2.0","id":id,"method":"objects/status","params":{"infobase":"demo","sourceDir":tree}})));
    }
    frames.extend(Server::frame(&json!({"jsonrpc":"2.0","id":3003,"method":"objects/import/prepare","params":{"infobase":"demo","sourceDir":tree,"objects":["CommonModule.ФайловаяБазаПроверка"]}})));
    frames.extend(Server::frame(
        &json!({"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":3003}}),
    ));
    server.write_raw(&frames);
    for id in [3001, 3002] {
        assert!(server.response(&json!(id)).get("result").is_some());
    }
    let cancelled = server.response(&json!(3003));
    assert_eq!(cancelled["error"]["code"], -32800, "{cancelled}");
    assert_eq!(fs::read(db.join("1Cv8.1CD")).unwrap(), before);
    assert!(!ibcmd_filedb::backup_file(&db).exists());
    server.ok("shutdown", Value::Null);
    assert_eq!(server.finish(true), 0);
}

#[test]
fn editor_apply_requires_consent_and_leaves_file_db_to_client() {
    let corpus = Corpus::new("apply-contract");
    let db = corpus.root.join("disposable/1Cv8.1CD");
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    let input = fs::File::open(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny.1CD.gz"),
    )
    .unwrap();
    let mut decoder = flate2::read::GzDecoder::new(input);
    let mut output = fs::File::create(&db).unwrap();
    std::io::copy(&mut decoder, &mut output).unwrap();
    drop(output);
    // Exercise a lexical alias on every host; Windows TEMP may also use an
    // 8.3 short-name alias which Session::open resolves to its canonical path.
    let db = corpus.root.join("disposable/../disposable/1Cv8.1CD");
    let before = fs::read(&db).unwrap();
    let mut params = corpus.initialize_params();
    params["infobases"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"apply-file", "dbPath":db, "platform":"8.5.1"}));
    let mut server = Server::start(&corpus);
    let initialized = server.ok("initialize", params);
    assert!(
        initialized["capabilities"]["methods"]
            .as_array()
            .unwrap()
            .contains(&json!("config/apply"))
    );
    server.ok("infobases/connect", json!({"infobase":"apply-file"}));
    let plan = server.ok("config/apply/prepare", json!({"infobase":"apply-file"}));
    assert_eq!(plan["backend"], "external-native");
    assert_eq!(plan["modes"], json!(["exclusive"]));
    let canonical_db = fs::canonicalize(&db).unwrap();
    assert_eq!(plan["dbPath"], json!(canonical_db.parent().unwrap()));
    let planned_db = Path::new(plan["dbPath"].as_str().unwrap()).join("1Cv8.1CD");
    assert_eq!(fs::canonicalize(planned_db).unwrap(), canonical_db);
    let pending = server.ok("config/pending", json!({"infobase":"apply-file"}));
    assert_eq!(pending["conclusive"], true);
    assert_eq!(pending["pending"], false);
    assert_eq!(
        server.ok(
            "config/pending",
            json!({"infobase":"apply-file","presenceOnly":true})
        ),
        pending
    );
    assert_eq!(
        server.error(
            "config/pending",
            json!({"infobase":"apply-file","presenceOnly":"true"})
        ),
        -32602
    );
    let mut apply = json!({"infobase":"apply-file", "mode":"exclusive", "recoveryDir":corpus.root.join("recovery")});
    assert_eq!(server.error("config/apply", apply.clone()), -32015);
    apply["confirm"] = json!(true);
    assert_eq!(server.error("config/apply", apply.clone()), -32013);
    apply["mode"] = json!("dynamic");
    assert_eq!(server.error("config/apply", apply.clone()), -32602);
    apply["mode"] = json!("exclusive");
    apply["allowRestructure"] = json!("unknown");
    assert_eq!(server.error("config/apply", apply.clone()), -32602);
    apply["allowRestructure"] = json!("s1");
    apply["iHaveABackup"] = json!(true);
    apply["recoveryBackup"] = json!(corpus.root.join("backup.bak"));
    assert_eq!(server.error("config/apply", apply.clone()), -32602);
    apply.as_object_mut().unwrap().remove("recoveryBackup");
    apply["exclusivity"] = json!("invalid");
    assert_eq!(server.error("config/apply", apply.clone()), -32602);
    apply["exclusivity"] = json!("assumed");
    // Valid S1 + backup + assumed exclusivity parameters pass validation and reach the backend check.
    assert_eq!(server.error("config/apply", apply), -32013);
    assert_eq!(
        fs::read(&db).unwrap(),
        before,
        "preflight/refusals must not change database bytes"
    );
    // Extension RPC methods are advertised and enforce validation / consent / fingerprint binding.
    for method in [
        "extensions/list",
        "extensions/export",
        "extensions/import/prepare",
        "extensions/import",
        "extensions/apply/prepare",
        "extensions/apply",
    ] {
        assert!(
            initialized["capabilities"]["methods"]
                .as_array()
                .unwrap()
                .contains(&json!(method)),
            "missing advertised method {method}"
        );
    }
    let listed = server.ok("extensions/list", json!({"infobase":"apply-file"}));
    assert_eq!(listed["extensions"], json!([]));
    assert_eq!(
        server.error(
            "extensions/apply/prepare",
            json!({"infobase":"apply-file","extension":"MissingExt"})
        ),
        -32012
    );
    assert_eq!(
        server.error(
            "extensions/apply",
            json!({"infobase":"apply-file","extension":"MissingExt","confirm":false})
        ),
        -32015
    );
    assert_eq!(
        server.error(
            "extensions/import/prepare",
            json!({"infobase":"apply-file","extension":"../bad","cfePath":corpus.root.join("x.cfe")})
        ),
        -32602
    );
    let fake_cfe = corpus.root.join("candidate.cfe");
    fs::write(&fake_cfe, b"initial-bytes").unwrap();
    let prepared = server.ok(
        "extensions/import/prepare",
        json!({"infobase":"apply-file","extension":"TestExt","cfePath":fake_cfe}),
    );
    assert_eq!(prepared["preflight"]["backend"], "file-db-extension-stage");
    assert_eq!(prepared["preflight"]["sourceKind"], "cfe");
    assert_eq!(prepared["preflight"]["ready"], true);
    let plan_token = prepared["plan"].as_str().unwrap().to_owned();
    assert_eq!(
        server.error(
            "extensions/import",
            json!({"infobase":"apply-file","plan":plan_token,"confirm":false})
        ),
        -32015
    );
    // Modifying the prepared file invalidates the content-bound token before staging.
    fs::write(&fake_cfe, b"tampered-bytes").unwrap();
    assert_eq!(
        server.error(
            "extensions/import",
            json!({"infobase":"apply-file","plan":plan_token,"confirm":true})
        ),
        -32014
    );
    assert_eq!(
        fs::read(&db).unwrap(),
        before,
        "extension preflight/refusals must not change database bytes"
    );
    server.ok("shutdown", json!({}));
    assert_eq!(server.finish(true), 0);
}

#[path = "common/selected_export_fixture.rs"]
mod selected_export_fixture;

#[test]
fn rpc_incomplete_selected_exports_refuse_before_any_plan_or_workspace_write() {
    let mut failures = Vec::new();
    for asset in [false, true] {
        let corpus = Corpus::new("incomplete-export");
        let db = corpus.root.join("incomplete.1CD");
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(
            fs::File::open(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/file-infobase/tiny.1CD.gz"),
            )
            .unwrap(),
        )
        .read_to_end(&mut bytes)
        .unwrap();
        fs::write(&db, bytes).unwrap();
        if asset {
            selected_export_fixture::install_unadmitted_form_asset(&db, true);
        } else {
            selected_export_fixture::install_unadmitted_common_module_descriptor(&db);
        }
        let name = if asset {
            "CommonForm.OpaqueForm"
        } else {
            "CommonModule.ФайловаяБазаПроверка"
        };
        let source = corpus.root.join("source");
        fs::create_dir(&source).unwrap();
        for path in if asset {
            vec![
                "CommonForms/OpaqueForm.xml",
                "CommonForms/OpaqueForm/Ext/Form.xml",
            ]
        } else {
            vec![
                "CommonModules/ФайловаяБазаПроверка.xml",
                "CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl",
            ]
        } {
            let target = source.join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, b"keep selected local bytes").unwrap();
        }
        let mut config = ibcmd_rs::stored_objects::StoredConfiguration::new(
            ibcmd_rs::stored_objects::ConfigSource::FileDb(db.clone()),
            ibcmd_rs::platform::parse("8.5.1").unwrap(),
        );
        fs::write(
            source.join("ConfigDumpInfo.xml"),
            config.native_config_dump_info().unwrap(),
        )
        .unwrap();
        let before = common::files(&source);
        let database = fs::read(&db).unwrap();
        let mut server = Server::start(&corpus);
        let mut params = corpus.initialize_params();
        params["protocolVersion"] = json!("1.4");
        params["infobases"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":"incomplete", "dbPath":db, "platform":"8.5.1"}));
        server.ok("initialize", params);
        // Repeat on one session so maps cached by the first call cannot authorize
        // another publication; RPC errors must never contain a publishable result.
        for attempt in 0..2 {
            for method in ["objects/exportPlan", "objects/export"] {
                let stage = corpus.root.join(format!("stage-{attempt}"));
                fs::create_dir_all(&stage).unwrap();
                let target = if method == "objects/exportPlan" {
                    &stage
                } else {
                    &source
                };
                let response=server.call(method,json!({"infobase":"incomplete", "objects":[name], "sourceDir":source,"targetDir":target}));
                let preserved =
                    common::files(&source) == before && common::files(&stage).is_empty();
                eprintln!(
                    "RPC {method} asset={asset} attempt={attempt}: error={}, preserved={preserved}",
                    response.get("error").is_some()
                );
                if response.get("error").is_none() || response.get("result").is_some() || !preserved
                {
                    failures.push(format!("{method} asset={asset} attempt={attempt}, preserved={preserved}: {response}"));
                }
            }
        }
        assert_eq!(fs::read(&db).unwrap(), database);
        server.ok("shutdown", Value::Null);
        assert_eq!(server.finish(true), 0);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[path = "common/mcp_export_fixture.rs"]
mod read_fixture;
#[test]
fn source_read_refuses_only_requested_invalid_descriptor_cold_and_cached() {
    use read_fixture::{Case, Scenario};
    let mut failures = Vec::new();
    for (rows, scenario) in [
        (false, Scenario::NestedInvalid),
        (true, Scenario::NestedInvalid),
        (false, Scenario::LegacyNestedInvalid),
        (true, Scenario::LegacyNestedInvalid),
    ] {
        let case = Case::new(scenario, rows);
        let before = case.input();
        let corpus = Corpus {
            root: case.root.clone(),
            settings: case.settings.clone(),
            _scratch: None,
        };
        let mut server = Server::start(&corpus);
        server.ok(
            "initialize",
            json!({"protocolVersion":"1.4", "workspaceFolder":case.root}),
        );
        for _ in 0..2 {
            let response = server.call(
                "source/read",
                json!({"infobase":"demo","path":"Catalogs/CorpusList/Forms/ListForm.xml"}),
            );
            if response.get("error").is_none() {
                failures.push(format!("rows={rows}: {response}"));
            }
            for path in [
                "Catalogs/CorpusList.xml",
                "Catalogs/CorpusList/Forms/ListForm/Ext/Form/Module.bsl",
                "Catalogs/CorpusList/Forms/ListForm/Ext/Form.xml",
            ] {
                let valid = server.ok("source/read", json!({"infobase":"demo","path":path}));
                assert_eq!(valid["exists"], true, "{path}");
            }
            let missing = server.ok("source/read", json!({"infobase":"demo","path":"Catalogs/CorpusList/Forms/ListForm/Ext/nonexistent.txt"}));
            assert_eq!(missing["exists"], false);
        }
        server.finish(true);
        assert_eq!(case.input(), before);
    }
    assert!(
        failures.is_empty(),
        "RPC returned guessed descriptor: {failures:?}"
    );
}

#[test]
fn sql_import_checks_consent_and_worker_returns_source_errors_on_stdio() {
    let corpus = Corpus::new("sql-import-guards");
    let mut init = corpus.initialize_params();
    init["infobases"].as_array_mut().unwrap().push(json!({
        "id":"sql", "name":"guard", "server":"127.0.0.1,1", "platform":"8.3.27"
    }));
    let mut server = Server::start(&corpus);
    server.ok("initialize", init);
    let tree = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny-xml");
    let mut request = json!({"infobase":"sql","sourceDir":tree,"objects":["Configuration"]});
    assert_eq!(server.error("objects/import", request.clone()), -32015);
    request["confirm"] = json!(true);
    for _ in 0..2 {
        let error = server.call("objects/import", request.clone())["error"].clone();
        assert_eq!(error["code"], -32014);
        assert!(
            error["message"].as_str().unwrap().contains("XML 2.21"),
            "{error}"
        );
    }
    server.ok("shutdown", Value::Null);
    assert_eq!(server.finish(true), 0);
}

/// Seed a fresh ibcmd_rs_376_<suffix> SQL database from the committed tiny.cf.
/// The caller owns the database and removes it after inspecting ConfigSave.
#[test]
#[ignore = "requires a disposable native SQL infobase and a validated server certificate"]
fn sql_import_and_pending_through_stdio() {
    let db = std::env::var("IBCMD_EDITOR_TEST_DATABASE").expect("disposable database");
    assert!(db.strip_prefix("ibcmd_rs_376_").is_some_and(
        |suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
    ));
    let host = std::env::var("IBCMD_EDITOR_TEST_SERVER").expect("SQL Server address");
    let corpus = Corpus::new("sql-import-pending");
    let mut server = Server::start(&corpus);
    let mut init = corpus.initialize_params();
    init["infobases"].as_array_mut().unwrap().push(json!({
        "id":"sql", "name":db, "server":host, "platform":"8.5.1"
    }));
    server.ok("initialize", init);
    let mut login = json!({"infobase":"sql","auth":"windows"});
    if let Ok(user) = std::env::var("IBCMD_EDITOR_TEST_USER") {
        login["auth"] = json!("sql");
        login["user"] = json!(user);
        login["password"] = json!(std::env::var("IBCMD_EDITOR_TEST_PASSWORD").unwrap());
    }
    server.ok("infobases/connect", login.clone());
    let base = json!({"infobase":"sql"});
    let presence = json!({"infobase":"sql","presenceOnly":true});
    let empty = server.ok("config/pending", presence.clone());
    assert_eq!(
        empty,
        json!({"pending":false,"stagedRows":0,"conclusive":true,"needsRestructuring":null})
    );
    let tree = server.ok("tree/children", base.clone());
    assert!(!tree["nodes"].as_array().unwrap().is_empty());
    let object = "CommonModule.ФайловаяБазаПроверка";
    let module = "CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl";
    let source = corpus.root.join("source");
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/file-infobase/tiny-xml");
    for (name, bytes) in common::files(&fixture) {
        let target = source.join(name);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    server.ok(
        "objects/export",
        json!({"infobase":"sql","objects":[object],"targetDir":source}),
    );
    let original = server.ok("source/read", json!({"infobase":"sql","path":module}));
    let text = fs::read_to_string(source.join(module)).unwrap();
    assert_eq!(original["content"], text);
    assert_eq!(text.as_bytes(), fs::read(fixture.join(module)).unwrap());
    let mut import = json!({"infobase":"sql","sourceDir":source,"objects":[object],"verify":true});
    assert_eq!(
        server.ok("objects/status", import.clone())["objects"][0]["status"],
        "same"
    );
    fs::write(
        source.join(module),
        format!("{text}\r\n// SQL editor stage\r\n"),
    )
    .unwrap();
    assert_eq!(
        server.ok("objects/status", import.clone())["objects"][0]["status"],
        "modified"
    );
    assert_eq!(server.error("objects/import", import.clone()), -32015);
    assert_eq!(server.ok("config/pending", presence.clone()), empty);
    import["confirm"] = json!(true);
    let result = server.ok("objects/import", import.clone());
    assert!(
        result["report"]["verification"]["checked_files"]
            .as_u64()
            .unwrap()
            > 0
    );
    let pending = server.ok("config/pending", presence);
    let detailed = server.ok("config/pending", base);
    assert_eq!(pending["pending"], true);
    assert!(pending["stagedRows"].as_u64().unwrap() > 0);
    assert_eq!(pending["stagedRows"], detailed["stagedRows"]);
    assert!(pending["needsRestructuring"].is_null());
    assert!(detailed["verdict"].is_object());
    assert_eq!(detailed["needsRestructuring"], false);
    // Simulate a different writer updating an unrelated active generation between
    // two requests on this same editor session. Inspect the actual staged row.
    use ibcmd_sql::{SqlBackend, SqlExec, SqlOptions, SqlParam, SqlValue};
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: None,
        bcp: None,
        server: &host,
        user: login["user"].as_str(),
        password: login["password"].as_str(),
        password_env: "IBCMD_EDITOR_TEST_PASSWORD",
        trust_server_certificate: false,
    })
    .unwrap();
    let SqlBackend::Client(client) = sql.backend() else {
        panic!("expected built-in client")
    };
    let versions = |table: &str| {
        let query = format!(
            "SELECT BinaryData FROM [{db}].dbo.[{table}] WHERE FileName=N'versions' AND PartNo=0"
        );
        let Some(SqlValue::Binary(blob)) = client.query_scalar(&query, &[]).unwrap() else {
            panic!("missing {table} versions row")
        };
        blob
    };
    let read_params = json!({"infobase":"sql","path":module});
    let before = server.ok("source/read", read_params.clone());
    assert_eq!(server.ok("source/read", read_params.clone()), before);
    let addressed = json!({
        "infobase": "sql",
        "path": module,
        "objectId": "6d1c2a0e-1cd0-4f00-9a00-000000000001"
    });
    assert_eq!(server.ok("source/read", addressed.clone()), before);
    assert_eq!(
        server.error(
            "source/read",
            json!({
                "infobase": "sql",
                "path": module,
                "objectId": "9a236262-c0b7-41e5-a4f6-48c9778f198e"
            })
        ),
        -32014
    );
    let language = "9a236262-c0b7-41e5-a4f6-48c9778f198e";
    let body_row = "6d1c2a0e-1cd0-4f00-9a00-000000000001.0";
    // The physical versions row can stay identical across an overlay transition.
    // The alias must supersede the active module only while its marker is present.
    let generation_id = "06cb0442-0c47-4fad-986a-f08f28287c1b";
    let alias = format!(
        "{}_dynupdate_{generation_id}.0",
        body_row.strip_suffix(".0").unwrap()
    );
    let marker = format!("{{1,1,{generation_id}}}");
    let aliased_text = format!("{text}\r\n// SQL generation overlay\r\n");
    let blob = ibcmd_module_blob::pack_module_blob_bytes(aliased_text.as_bytes(), None, None)
        .unwrap()
        .blob;
    let insert_row = format!(
        "INSERT INTO [{db}].dbo.Config (FileName, Creation, Modified, Attributes, DataSize, BinaryData, PartNo) \
         SELECT @P1, Creation, Modified, Attributes, @P2, @P3, PartNo FROM [{db}].dbo.Config \
         WHERE FileName=N'{body_row}' AND PartNo=0"
    );
    for (name, bytes) in [
        (&alias[..], &blob[..]),
        ("DynamicallyUpdated", marker.as_bytes()),
    ] {
        assert_eq!(
            client
                .execute(
                    &insert_row,
                    &[
                        SqlParam::Text(name),
                        SqlParam::I64(bytes.len() as i64),
                        SqlParam::Binary(bytes),
                    ]
                )
                .unwrap(),
            1
        );
    }
    let overlaid = server.ok("source/read", read_params.clone());
    assert_eq!(server.ok("source/read", addressed.clone()), overlaid);
    assert_eq!(overlaid["content"], aliased_text);
    assert_eq!(overlaid["version"], before["version"]);
    let delete_rows =
        format!("DELETE FROM [{db}].dbo.Config WHERE FileName IN (N'DynamicallyUpdated', @P1)");
    assert_eq!(
        client
            .execute(&delete_rows, &[SqlParam::Text(&alias)])
            .unwrap(),
        2
    );
    assert_eq!(server.ok("source/read", read_params.clone()), before);

    // A cached read and a fresh inventory must both reject a malformed part.
    for (change, restore) in [
        ("FileName=N'Versions'", "FileName=N'versions'"),
        ("DataSize=DataSize+1", "DataSize=DataSize-1"),
    ] {
        let update = |assignment: &str| {
            let query = format!(
                "UPDATE [{db}].dbo.Config SET {assignment} WHERE FileName IN (N'versions', N'Versions') AND PartNo=0"
            );
            assert_eq!(client.execute(&query, &[]).unwrap(), 1);
        };
        update(change);
        let error = server.error("source/read", read_params.clone());
        update(restore);
        assert_eq!(error, -32014);
        assert_eq!(server.ok("source/read", read_params.clone()), before);
    }

    let patch = ibcmd_module_blob::patch_versions_blob_bytes(
        &versions("Config"),
        &[language.into(), body_row.into()],
        false,
    )
    .unwrap();
    let generation = &patch
        .replacements
        .iter()
        .find(|r| r.name == language)
        .unwrap()
        .new_uuid;
    let entry = format!("\"{language}\",{generation}");
    let staged_versions = || {
        String::from_utf8(ibcmd_module_blob::inflate_raw(&versions("ConfigSave")).unwrap()).unwrap()
    };
    assert!(!staged_versions().contains(&entry));
    let update = format!(
        "UPDATE [{db}].dbo.Config SET BinaryData=@P1, DataSize=@P2 WHERE FileName=N'versions' AND PartNo=0"
    );
    assert_eq!(
        client
            .execute(
                &update,
                &[
                    SqlParam::Binary(&patch.blob),
                    SqlParam::I64(patch.blob.len() as i64)
                ]
            )
            .unwrap(),
        1
    );
    let after = server.ok("source/read", read_params);
    assert_eq!(server.ok("source/read", addressed), after);
    assert_ne!(after["version"], before["version"]);
    assert_eq!(after["content"], before["content"]);
    fs::write(
        source.join(module),
        format!("{text}\r\n// second SQL editor stage\r\n"),
    )
    .unwrap();
    let second = server.ok("objects/import", import);
    assert!(
        second["report"]["verification"]["checked_files"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(
        staged_versions().contains(&entry),
        "second import lost the active language generation"
    );
    server.ok("shutdown", Value::Null);
    assert_eq!(server.finish(true), 0);
}
