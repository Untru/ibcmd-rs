//! Offline round trips of the coverage corpus through ibcmd-rs's own writers
//! (#674).
//!
//! `coverage_corpus` reads the platform's `.cf` of each set. This suite starts
//! from the platform's XML instead, writes it with ibcmd-rs into a store,
//! reads it back and compares the result with that XML, variant by variant:
//!
//! - `xml-cf-xml`: `cf bootstrap` of `native/` into a `.cf` (`.cfe`, `.epf`,
//!   `.erf`), then `cf export`;
//! - `xml-file-infobase-xml`: `infobase config import --db-path`
//!   of `native/` into the empty file infobase the platform made
//!   (`tests/fixtures/file-infobase/empty.1CD.gz`), then
//!   `infobase config export --db-path` (configurations only).
//!
//! It starts from the corpus's all-in-one sets: each build's `combined`
//! configuration, the `combined` extension and the `combined-epf` and
//! `combined-erf` external files. Class sets with historical failures in
//! `tests/fixtures/coverage/round-trip.json` are also run independently,
//! even when the corresponding combined set succeeds. If CF compilation of
//! a combined set fails, also diagnose the remaining class sets. Set
//! `IBCMD_ROUND_TRIP_ALL=1` for every class set on every applicable route.
//!
//! All platform-proven variants must come back byte for byte. Historical
//! entries describe previous failures for diagnostics and never waive a
//! regression. A missing listed set is itself a regression.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use serde_json::Value;

#[path = "common/coverage_compare.rs"]
mod coverage_compare;

use coverage_compare::{
    TempDirectory, Verdict, cf_export_with_base, cf_export_with_selector, compare, coverage_sets,
    decode_base64, extension_base_source, read_tree, sha256_hex,
};

#[path = "common/coverage_paths.rs"]
mod coverage_paths;

const EXPECTATIONS: &str = "round-trip.json";

/// The last line of every refused `infobase config import`.
const IMPORT_FAILED: &str = "Импорт конфигурации из XML завершен с ошибкой";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Route {
    CfBootstrap,
    FileInfobase,
}

impl Route {
    const ALL: [Route; 2] = [Route::CfBootstrap, Route::FileInfobase];

    fn key(self) -> &'static str {
        match self {
            Route::CfBootstrap => "xml-cf-xml",
            Route::FileInfobase => "xml-file-infobase-xml",
        }
    }
}

/// What one route made of one set.
#[derive(Debug)]
enum Outcome {
    /// The route refused the whole set: each file it named, with the first
    /// message for it.
    Refused(BTreeMap<String, String>),
    /// A verdict per variant; a refused variant carries the first file the
    /// writer named.
    Compared(BTreeMap<String, (Verdict, Option<String>)>),
}

fn coverage_root() -> PathBuf {
    coverage_paths::root().join("coverage")
}

/// `8.5.1.1150/combined`, `8.5.1.1150/extensions/combined`: the set's place
/// in the corpus.
fn set_key(set: &Path) -> String {
    set.strip_prefix(coverage_root())
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

/// The corpus's all-in-one sets: each build's combined configuration and the
/// extension and external files that hold every case of their kind.
fn is_combined(set: &Path, manifest: &Value) -> bool {
    let name = set.file_name().unwrap().to_string_lossy();
    match manifest["kind"].as_str() {
        Some("combined") => true,
        Some("extension" | "external") => name.starts_with("combined"),
        _ => false,
    }
}

/// Some whole container families have no entries in the known-gap baseline.
/// A valid corpus without one of them would otherwise silently skip that route.
fn missing_combined_families<'a>(
    measured: impl IntoIterator<Item = (Route, &'a Value, &'a Outcome)>,
) -> Vec<&'static str> {
    const REQUIRED: [&str; 5] = ["CF", "file infobase", "CFE", "EPF", "ERF"];
    let mut covered = BTreeSet::new();
    for (route, manifest, outcome) in measured {
        let Outcome::Compared(verdicts) = outcome else {
            continue;
        };
        for variant in manifest["variants"].as_array().into_iter().flatten() {
            let verdict = variant["name"].as_str().and_then(|name| verdicts.get(name));
            if variant["status"] != "platform_proven"
                || !matches!(verdict, Some((Verdict::Equal | Verdict::Different(_), _)))
                || !variant["files"]
                    .as_array()
                    .is_some_and(|files| !files.is_empty())
            {
                continue;
            }
            let extension = variant["file"]["path"]
                .as_str()
                .and_then(|name| Path::new(name.trim_end_matches(".b64")).extension())
                .and_then(|extension| extension.to_str());
            let family = match (route, manifest["kind"].as_str(), extension) {
                (Route::CfBootstrap, Some("combined"), _) => "CF",
                (Route::FileInfobase, Some("combined"), _) => "file infobase",
                (Route::CfBootstrap, Some("extension"), Some("cfe")) => "CFE",
                (Route::CfBootstrap, Some("external"), Some("epf")) => "EPF",
                (Route::CfBootstrap, Some("external"), Some("erf")) => "ERF",
                _ => continue,
            };
            covered.insert(family);
        }
    }
    REQUIRED
        .into_iter()
        .filter(|family| !covered.contains(family))
        .collect()
}

#[test]
fn round_trip_requires_a_proven_case_in_each_requested_family() {
    let compared = || {
        Outcome::Compared(BTreeMap::from([(
            "Test".to_owned(),
            (Verdict::Equal, None),
        )]))
    };
    let job = |route, kind, file, status| {
        (
            route,
            serde_json::json!({
                "kind": kind,
                "variants": [{
                    "name": "Test",
                    "status": status,
                    "file": {"path": file},
                    "files": [{"path": "Test.xml"}]
                }]
            }),
            compared(),
        )
    };
    let mut jobs = vec![
        job(
            Route::CfBootstrap,
            "combined",
            "combined.cf.b64",
            "platform_proven",
        ),
        job(
            Route::FileInfobase,
            "combined",
            "combined.cf.b64",
            "platform_proven",
        ),
        job(
            Route::CfBootstrap,
            "extension",
            "combined.cfe.b64",
            "platform_proven",
        ),
        job(
            Route::CfBootstrap,
            "external",
            "combined.epf.b64",
            "platform_proven",
        ),
        job(
            Route::CfBootstrap,
            "external",
            "combined.erf.b64",
            "platform_proven",
        ),
    ];
    let missing = |jobs: &[(Route, Value, Outcome)]| {
        missing_combined_families(
            jobs.iter()
                .map(|(route, manifest, outcome)| (*route, manifest, outcome)),
        )
    };
    jobs[4].2 = Outcome::Compared(BTreeMap::from([(
        "Test".to_owned(),
        (
            Verdict::Different("a known XML difference".to_owned()),
            None,
        ),
    )]));
    assert!(missing(&jobs).is_empty());
    jobs[1].2 = Outcome::Refused(BTreeMap::from([(
        "Test.xml".to_owned(),
        "known refusal".to_owned(),
    )]));
    jobs[2].2 = Outcome::Compared(BTreeMap::from([(
        "Test".to_owned(),
        (Verdict::Refused, None),
    )]));
    jobs[3].1["variants"][0]["status"] = serde_json::json!("platform_refused");
    assert_eq!(missing(&jobs), ["file infobase", "CFE", "EPF"]);
    jobs.remove(1);
    assert_eq!(missing(&jobs), ["file infobase", "CFE", "EPF"]);
}

fn ibcmd_rs(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        .env("PATH", "")
        .env("IBCMD_RS_REPORT_ISSUE", "0")
        .env("IBCMD_RS_TELEMETRY", "0")
        .output()
        .expect("run ibcmd-rs")
}

/// A writer's message as the expectations spell it: a path under the corpus
/// is written from the set's `native/` with `/`, whatever the runner's
/// checkout path and separator. The writers' messages hold no other `\`, so
/// every one is read as a separator: a Windows path may mix both (the root
/// joins `tests/fixtures/1c-fixtures` to the manifest directory, and a path
/// rebuilt by components spells `\` throughout). The file infobase import
/// names the files it read by their canonical Windows path, which carries the
/// verbatim prefix `\\?\`.
fn normalized(text: &str) -> String {
    let root = coverage_root().to_string_lossy().replace('\\', "/");
    let mut text = text
        .replace('\\', "/")
        .replace(&format!("//?/{root}"), "<coverage>")
        .replace(&root, "<coverage>");
    let mut out = String::new();
    while let Some(start) = text.find("<coverage>") {
        out.push_str(&text[..start]);
        let rest = &text[start + "<coverage>".len()..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let path = rest[..end].to_owned();
        // `<coverage>/<set>/native/<file>` names `<file>` of the set.
        out.push_str(
            path.split_once("/native/")
                .map_or(path.as_str(), |(_, file)| file),
        );
        text = rest[end..].to_owned();
    }
    out + &text
}

/// The files a refusing command names. `cf bootstrap` reports them in the
/// `message` of its JSON report, `infobase config import` on its `[ERROR]`
/// lines: one line per rejected row, `<file> <part>: <reason>`, under a
/// header line that ends with `:`. Any other line (but the import's closing
/// line) is kept under `*`, so a refusal of a new kind is never hidden
/// behind the files a known one names.
fn refused_files(output: &Output) -> BTreeMap<String, String> {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let report = [text(&output.stdout), text(&output.stderr)]
        .into_iter()
        .find_map(|text| {
            let start = text.find('{')?;
            serde_json::Deserializer::from_str(&text[start..])
                .into_iter::<Value>()
                .next()
                .and_then(Result::ok)
        });
    let message = match report
        .as_ref()
        .and_then(|report| report["errors"].get(0))
        .and_then(|error| error["message"].as_str())
    {
        Some(message) => message.to_owned(),
        None => text(&output.stderr)
            .lines()
            .filter_map(|line| line.strip_prefix("[ERROR]"))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let mut files = BTreeMap::new();
    let mut unnamed = Vec::new();
    for line in message.lines().map(str::trim) {
        if line.is_empty() || line.ends_with(':') {
            continue;
        }
        let file = line.split(' ').next().unwrap_or_default();
        if line.contains(": ") && (file.ends_with(".xml") || file.ends_with(".bsl")) {
            let reason = line.split_once(": ").unwrap().1;
            files
                .entry(file.to_owned())
                .or_insert_with(|| normalized(reason));
        } else if line != IMPORT_FAILED {
            unnamed.push(normalized(line));
        }
    }
    if !unnamed.is_empty() || files.is_empty() {
        files.insert("*".to_owned(), unnamed.join(" / "));
    }
    files
}

/// A release alias can select a different stored spelling within XML 2.21.
fn platform(set_key: &str) -> String {
    let build = set_key.split('/').next().unwrap();
    ibcmd_platform_spec::platform::parse(build).expect("unregistered corpus build");
    build.to_owned()
}

/// `cf bootstrap` of `source` into `output`, then `cf export`; the tree, or
/// the files the bootstrap refused.
fn through_cf(
    source: &Path,
    output: &Path,
    base_free: bool,
    platform: &str,
    base_source: Option<&Path>,
) -> Result<BTreeMap<String, Vec<u8>>, BTreeMap<String, String>> {
    let mut args: Vec<&std::ffi::OsStr> = vec!["cf".as_ref(), "bootstrap".as_ref()];
    if base_free {
        args.push("--base-free".as_ref());
    }
    args.extend([
        "--platform".as_ref(),
        platform.as_ref(),
        source.as_os_str(),
        output.as_os_str(),
    ]);
    if let Some(base) = base_source {
        args.extend(["--base-source".as_ref(), base.as_os_str()]);
    }
    let built = ibcmd_rs(&args);
    if !built.status.success() {
        return Err(refused_files(&built));
    }
    let tree = output.with_extension("export");
    // XML 2.21 alone cannot select the empty DCS picture spelling.
    let exported = cf_export_with_selector(output, &tree, ["--platform", platform], base_source);
    match exported {
        Ok(exported) if exported.refusal.is_none() => Ok(exported.files),
        Ok(exported) => Err(BTreeMap::from([(
            "*".to_owned(),
            format!("cf export: {}", exported.refusal.unwrap()),
        )])),
        Err(message) => Err(BTreeMap::from([(
            "*".to_owned(),
            format!("cf export: {message}"),
        )])),
    }
}

/// The platform's empty file infobase (`tests/fixtures/file-infobase`).
fn empty_infobase(dir: &Path) -> PathBuf {
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(
        fs::File::open(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("fixtures")
                .join("file-infobase")
                .join("empty.1CD.gz"),
        )
        .unwrap(),
    )
    .read_to_end(&mut bytes)
    .unwrap();
    fs::create_dir_all(dir).unwrap();
    fs::write(dir.join("1Cv8.1CD"), bytes).unwrap();
    dir.to_path_buf()
}

/// `infobase config import` of `source` into an empty file infobase, then
/// `infobase config export`; the tree, or the files the import refused.
fn through_file_infobase(
    platform: &str,
    source: &Path,
    work: &Path,
) -> Result<BTreeMap<String, Vec<u8>>, BTreeMap<String, String>> {
    let db = empty_infobase(&work.join("db"));
    let mut db_path = std::ffi::OsString::from("--db-path=");
    db_path.push(&db);
    let imported = ibcmd_rs(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "import".as_ref(),
        "--platform".as_ref(),
        platform.as_ref(),
        &db_path,
        source.as_os_str(),
    ]);
    if !imported.status.success() {
        return Err(refused_files(&imported));
    }
    let tree = work.join("export");
    let exported = ibcmd_rs(&[
        "infobase".as_ref(),
        "config".as_ref(),
        "export".as_ref(),
        "--platform".as_ref(),
        platform.as_ref(),
        &db_path,
        tree.as_os_str(),
    ]);
    if !exported.status.success() {
        return Err(refused_files(&exported));
    }
    Ok(read_tree(&tree))
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

// Whole-tree check. Variant paths do not cover shared files or new siblings.
// The input maps already omit ConfigDumpInfo.xml, like the per-variant check.
fn compare_complete_tree(
    native: &BTreeMap<String, Vec<u8>>,
    ours: &BTreeMap<String, Vec<u8>>,
) -> Verdict {
    for (path, expected) in native {
        match ours.get(path) {
            Some(actual) if actual == expected => {}
            Some(_) => return Verdict::Different(format!("{path} (content differs)")),
            None => return Verdict::Different(format!("{path} (not written)")),
        }
    }
    if let Some(extra) = ours.keys().find(|path| !native.contains_key(*path)) {
        return Verdict::Different(format!("{extra} (not written by the platform)"));
    }
    Verdict::Equal
}
#[test]
fn complete_tree_checks_paths_outside_the_variant() {
    let native = BTreeMap::from([
        ("Catalogs/Entry.xml".to_owned(), vec![1u8]),
        ("Configuration.xml".to_owned(), vec![2u8]),
    ]);
    let compare_set = |actual: &BTreeMap<String, Vec<u8>>| compare_complete_tree(&native, actual);
    assert_eq!(compare_set(&native), Verdict::Equal);
    for path in ["Ext/Unknown.xml", "Catalogs/Other.xml", "OtherModule.bsl"] {
        let mut more = native.clone();
        more.insert(path.to_owned(), Vec::new());
        assert!(
            matches!(compare_set(&more), Verdict::Different(message) if message.contains(path)),
            "lost {path}"
        );
    }
    let mut changed = native.clone();
    changed.insert("Configuration.xml".to_owned(), vec![9]);
    assert!(matches!(compare_set(&changed), Verdict::Different(_)));
    changed.remove("Configuration.xml");
    assert!(matches!(compare_set(&changed), Verdict::Different(_)));
}

/// One route over one set; `None` when the route does not apply to it.
fn measure(set: &Path, manifest: &Value, route: Route, work: &Path) -> Option<Outcome> {
    let key = set_key(set);
    let platform = platform(&key);
    let native_root = set.join("native");
    let native = read_tree(&native_root);
    let kind = manifest["kind"].as_str().unwrap_or("configuration");
    let variants = manifest["variants"].as_array().unwrap();
    let mut claimed = Default::default();
    let mut verdicts = BTreeMap::new();

    if matches!(kind, "external" | "extension") {
        if route != Route::CfBootstrap {
            return None;
        }
        // One file per variant, written and read on its own.
        for variant in variants {
            let name = variant["name"].as_str().unwrap().to_owned();
            if variant["status"] == "platform_refused" {
                verdicts.insert(name, (Verdict::PlatformRefused, None));
                continue;
            }
            let encoded = variant["file"]["path"].as_str().unwrap();
            let extension = Path::new(encoded.trim_end_matches(".b64"))
                .extension()
                .unwrap()
                .to_owned();
            let variant_work = work.join(&name);
            fs::create_dir_all(&variant_work).unwrap();
            let (source, base_free) = if kind == "extension" {
                (native_root.join(&name), false)
            } else {
                // An external file's tree is `<name>.xml` plus `<name>/`.
                let source = variant_work.join("source");
                fs::create_dir_all(&source).unwrap();
                let root_file = format!("{name}.xml");
                fs::copy(native_root.join(&root_file), source.join(&root_file)).unwrap();
                if native_root.join(&name).is_dir() {
                    copy_tree(&native_root.join(&name), &source.join(&name));
                }
                (source, true)
            };
            let output = variant_work.join(&name).with_extension(extension);
            let base = extension_base_source(set);
            let expected_tree = read_tree(&source);
            let verdict = match through_cf(&source, &output, base_free, &platform, base.as_deref())
            {
                Ok(files) => {
                    let whole = compare_complete_tree(&expected_tree, &files);
                    let files = if kind == "extension" {
                        files
                            .into_iter()
                            .map(|(path, bytes)| (format!("{name}/{path}"), bytes))
                            .collect()
                    } else {
                        files
                    };
                    let listed = compare(
                        variant,
                        &native,
                        &files,
                        std::slice::from_ref(&name),
                        &mut claimed,
                        &key,
                    );
                    (
                        if listed == Verdict::Equal {
                            whole
                        } else {
                            listed
                        },
                        None,
                    )
                }
                Err(files) => {
                    eprintln!("{key}/{name}: {files:?}");
                    (Verdict::Refused, files.keys().next().cloned())
                }
            };
            verdicts.insert(name, verdict);
        }
        return Some(Outcome::Compared(verdicts));
    }

    let ours = match route {
        Route::CfBootstrap => through_cf(&native_root, &work.join("set.cf"), true, &platform, None),
        Route::FileInfobase => through_file_infobase(&platform, &native_root, work),
    };
    let ours = match ours {
        Ok(ours) => ours,
        Err(files) => return Some(Outcome::Refused(files)),
    };
    let collection = manifest["collection"].as_str();
    for variant in variants {
        let name = variant["name"].as_str().unwrap().to_owned();
        if variant["status"] == "platform_refused" {
            verdicts.insert(name, (Verdict::PlatformRefused, None));
            continue;
        }
        let own = match collection {
            Some(collection) => format!("{collection}/{name}"),
            None => name.clone(),
        };
        let verdict = compare(variant, &native, &ours, &[own], &mut claimed, &key);
        verdicts.insert(name, (verdict, None));
    }
    if let difference @ Verdict::Different(_) = compare_complete_tree(&native, &ours) {
        verdicts.insert("<complete tree>".to_owned(), (difference, None));
    }
    Some(Outcome::Compared(verdicts))
}

/// Bound the number of concurrent writers even on large hosts:
/// each runs ibcmd-rs as child processes in a scratch directory of its own.
fn measure_all(jobs: &[(Route, PathBuf, Value)]) -> BTreeMap<(Route, String), Outcome> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(BTreeMap::new());
    let threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .min(jobs.len().clamp(1, 6));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((route, set, manifest)) =
                    jobs.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let temp = TempDirectory::new();
                    if let Some(outcome) = measure(set, manifest, *route, &temp.0) {
                        results
                            .lock()
                            .unwrap()
                            .insert((*route, set_key(set)), outcome);
                    }
                }
            });
        }
    });
    results.into_inner().unwrap()
}

fn job(route: Route, set: PathBuf) -> (Route, PathBuf, Value) {
    let manifest = serde_json::from_slice(&fs::read(set.join("manifest.json")).unwrap()).unwrap();
    (route, set, manifest)
}

/// `a/b/../c` as `a/c`: a combined set names the sets of another build
/// through `..`.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The sets a combined configuration was built from.
fn sources(set: &Path, manifest: &Value) -> Vec<PathBuf> {
    manifest["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|source| lexical(&set.parent().unwrap().join(source["path"].as_str().unwrap())))
        .collect()
}

/// The jobs of the sets a refused combined configuration was built from: the
/// writers are still compared on every class set they can write. Only
/// `cf bootstrap` takes this fallback. The file infobase import compiles the
/// same rows with the same base-free compiler: measured on the corpus, its
/// class sets would bring 7 more lines under comparison for 67 s more
/// processor time (`docs/test-audit.md`). A set that is also part of a combined
/// configuration the route writes is compared there already.
fn fallback_jobs(
    measured: &BTreeMap<(Route, String), Outcome>,
    jobs: &[(Route, PathBuf, Value)],
) -> Vec<(Route, PathBuf, Value)> {
    let combined = |refused: bool| {
        jobs.iter()
            .filter(move |(route, set, manifest)| {
                *route == Route::CfBootstrap
                    && manifest["kind"] == "combined"
                    && matches!(
                        measured.get(&(*route, set_key(set))),
                        Some(Outcome::Refused(_))
                    ) == refused
            })
            .flat_map(|(route, set, manifest)| {
                sources(set, manifest)
                    .into_iter()
                    .map(|source| (*route, source))
            })
            .collect::<std::collections::BTreeSet<_>>()
    };
    let written = combined(false);
    combined(true)
        .into_iter()
        .filter(|job| !written.contains(job))
        .map(|(route, set)| job(route, set))
        .collect()
}

fn listed(expectation: Option<&Value>, field: &str) -> BTreeMap<String, String> {
    expectation
        .and_then(|value| value[field].as_object())
        .map(|entries| {
            entries
                .iter()
                .map(|(name, reason)| (name.clone(), reason.as_str().unwrap().to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

/// How a variant fails to come back, as its expectation spells it: the first
/// file that differs, is not written or is written only by ibcmd-rs, or the
/// first file the writer refused (`*` when it named none).
fn gap_detail(verdict: &Verdict, refused: Option<&str>) -> String {
    match verdict {
        Verdict::Different(first) => match first.rsplit_once(" (") {
            Some((path, "not written)")) => format!("{path} not written"),
            Some((path, "not written by the platform)")) => {
                format!("{path} not written by the platform")
            }
            Some((path, _)) => format!("{path} differs"),
            None => first.clone(),
        },
        _ => format!("refused: {}", refused.unwrap_or("*")),
    }
}

/// The part of a listed reason after its issue references
/// (`#598: <detail>`, `#545 #627: <detail>`).
fn listed_detail(reason: &str) -> &str {
    reason.split_once(": ").map_or(reason, |(_, detail)| detail)
}

#[derive(Default)]
struct RoundTripReport {
    regressions: Vec<String>,
    known: Vec<String>,
    resolved: Vec<String>,
    summary: Vec<String>,
}

impl RoundTripReport {
    fn json(&self) -> Value {
        serde_json::json!({
            "regressions": self.regressions,
            "known": self.known,
            "resolved": self.resolved,
            "summary": self.summary,
        })
    }
}

/// Compare all measured outcomes before returning any regression verdict.
fn check(measured: &BTreeMap<(Route, String), Outcome>, expected: &Value) -> RoundTripReport {
    let mut report = RoundTripReport::default();
    for route in Route::ALL {
        let route_key = route.key();
        let expected_sets = expected[route_key].as_object().cloned().unwrap_or_default();
        let (mut sets, mut refused_sets, mut variants, mut equal, mut gaps) = (0, 0, 0, 0, 0);
        for ((measured_route, key), outcome) in measured {
            if *measured_route != route {
                continue;
            }
            sets += 1;
            let expectation = expected_sets.get(key);
            let listed_refused = listed(expectation, "refused");
            let listed_gaps = listed(expectation, "gaps");
            match outcome {
                Outcome::Refused(files) => {
                    refused_sets += 1;
                    report.summary.push(format!(
                        "{route_key} {key}: refused, {} files named",
                        files.len()
                    ));
                    for (file, reason) in files {
                        match listed_refused.get(file) {
                            None => report.regressions.push(format!(
                                "{route_key} {key}: {file} is refused and not listed: {reason}"
                            )),
                            Some(listed) if listed_detail(listed) != reason => {
                                report.regressions.push(format!(
                                    "{route_key} {key}: {file} is refused for another reason: {reason} (listed: {})",
                                    listed_detail(listed)
                                ))
                            }
                            Some(listed) => report.known.push(format!(
                                "{route_key} {key}: still known refusal: {file} ({listed})"
                            )),
                        }
                    }
                    for (file, reason) in &listed_refused {
                        if !files.contains_key(file) {
                            report.resolved.push(format!(
                                "{route_key} {key}: no longer refused (remove from refused): {file} ({reason})"
                            ));
                        }
                    }
                }
                Outcome::Compared(verdicts) => {
                    if !listed_refused.is_empty() {
                        // Its variants are compared all the same: one that
                        // does not come back fails until it is listed.
                        report.resolved.push(format!(
                            "{route_key} {key}: no longer refused (replace refused with its gaps)"
                        ));
                    }
                    for (variant, (verdict, message)) in verdicts {
                        if *verdict == Verdict::PlatformRefused {
                            continue;
                        }
                        variants += 1;
                        match (verdict, listed_gaps.get(variant)) {
                            (Verdict::Equal, None) => equal += 1,
                            (Verdict::Equal, Some(reason)) => {
                                equal += 1;
                                report.resolved.push(format!(
                                    "{route_key} {key}: newly equal (remove from gaps): {variant} ({reason})"
                                ));
                            }
                            (verdict, listed) => {
                                let detail = gap_detail(verdict, message.as_deref());
                                match listed {
                                    None => report.regressions.push(format!(
                                        "{route_key} {key}: {variant} does not round-trip: {detail}"
                                    )),
                                    Some(reason) if listed_detail(reason) != detail => {
                                        report.regressions.push(format!(
                                            "{route_key} {key}: {variant} does not round-trip another way: {detail} (listed: {})",
                                            listed_detail(reason)
                                        ))
                                    }
                                    Some(reason) => {
                                        gaps += 1;
                                        report.known.push(format!(
                                            "{route_key} {key}: still known gap: {variant} ({reason})"
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    for variant in listed_gaps.keys() {
                        if !verdicts.contains_key(variant) {
                            report.regressions.push(format!(
                                "{route_key} {key}: gaps name {variant}, which the set does not have"
                            ));
                        }
                    }
                }
            }
        }
        for key in expected_sets.keys() {
            if !measured.contains_key(&(route, key.clone())) {
                report.regressions.push(format!(
                    "{route_key}: {key} is listed but was not measured on this route"
                ));
            }
        }
        report.summary.push(format!(
            "{route_key}: sets {sets}, refused {refused_sets}; variants compared {variants}, equal {equal}, listed gaps {gaps}"
        ));
    }
    report
}

fn expectations() -> Value {
    serde_json::from_slice(
        &fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("fixtures")
                .join("coverage")
                .join(EXPECTATIONS),
        )
        .unwrap(),
    )
    .unwrap()
}

/// Every known gap is owned by an issue: its reason starts with the issue
/// references (`#598: …`, `#545 #627: …`).
#[test]
fn every_listed_gap_names_its_issue() {
    let names_issues = |reason: &str| {
        reason.split_once(": ").is_some_and(|(issues, _)| {
            issues.split(' ').all(|issue| {
                issue.strip_prefix('#').is_some_and(|number| {
                    !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
                })
            })
        })
    };
    let expected = expectations();
    let mut unowned = Vec::new();
    for route in Route::ALL {
        for (set, entries) in expected[route.key()].as_object().unwrap() {
            for field in ["refused", "gaps"] {
                for (name, reason) in listed(Some(entries), field) {
                    if !names_issues(&reason) {
                        unowned.push(format!("{} {set} {field} {name}: {reason}", route.key()));
                    }
                }
            }
        }
    }
    assert!(
        unowned.is_empty(),
        "known gaps without an issue:\n{}",
        unowned.join("\n")
    );
    assert!(names_issues("#545 #627: Catalogs/A.xml differs"));
    assert!(!names_issues("no issue yet: Catalogs/A.xml differs"));
    assert!(!names_issues("#: Catalogs/A.xml differs"));
}

#[test]
fn coverage_sets_round_trip_through_ibcmd_rs_writers() {
    let expected = expectations();
    let all = std::env::var_os("IBCMD_ROUND_TRIP_ALL").as_deref() == Some("1".as_ref());
    let jobs: Vec<_> = coverage_sets()
        .into_iter()
        .flat_map(|set| Route::ALL.map(|route| job(route, set.clone())))
        .filter(|(route, set, manifest)| {
            if *route == Route::FileInfobase
                && matches!(manifest["kind"].as_str(), Some("external" | "extension"))
            {
                return false;
            }
            all || is_combined(set, manifest) || expected[route.key()].get(set_key(set)).is_some()
        })
        .collect();
    let mut measured = measure_all(&jobs);
    // Preserve per-class diagnostics when a combined build fails, without
    // running a listed or explicitly requested class twice.
    let fallback: Vec<_> = fallback_jobs(&measured, &jobs)
        .into_iter()
        .filter(|(route, set, _)| !measured.contains_key(&(*route, set_key(set))))
        .collect();
    measured.extend(measure_all(&fallback));
    let mut report = check(&measured, &expected);
    for (route, set, _) in &jobs {
        let key = set_key(set);
        let exact = match measured.get(&(*route, key.clone())) {
            Some(Outcome::Compared(items)) => items
                .values()
                .all(|(verdict, _)| matches!(verdict, Verdict::Equal | Verdict::PlatformRefused)),
            _ => false,
        };
        if !exact {
            report
                .regressions
                .push(format!("set must round-trip: {route:?} {key}"));
        }
    }
    let measured_combined = jobs.iter().filter_map(|(route, set, manifest)| {
        if !is_combined(set, manifest) {
            return None;
        }
        measured
            .get(&(*route, set_key(set)))
            .map(|outcome| (*route, manifest, outcome))
    });
    for family in missing_combined_families(measured_combined) {
        report.regressions.push(format!(
            "no combined {family} case compared against platform-proven native files"
        ));
    }
    if let Some(path) = std::env::var_os("IBCMD_ROUND_TRIP_REPORT") {
        let bytes = serde_json::to_vec_pretty(&report.json()).expect("encode round-trip report");
        fs::write(PathBuf::from(path), bytes).expect("write round-trip report");
    }
    for line in report
        .summary
        .iter()
        .chain(&report.known)
        .chain(&report.resolved)
    {
        println!("{line}");
    }
    assert!(
        report.regressions.is_empty(),
        "coverage round trips regressed:\n{}",
        report.regressions.join("\n")
    );
}

// This specific CFE needs the main configuration's read-only name context.
// Every route is a strict equality check: no known-gap exceptions survive.
#[test]
fn real_world_extension_reports_all_regressions() {
    fn strict_export(
        cfe: &Path,
        out: &Path,
        base: &Path,
        build: &str,
        reference: &BTreeMap<String, Vec<u8>>,
        failures: &mut Vec<String>,
        label: &str,
    ) {
        let result = ibcmd_rs(&[
            "cf".as_ref(),
            "export".as_ref(),
            cfe.as_os_str(),
            out.as_os_str(),
            "--platform".as_ref(),
            build.as_ref(),
            "--base-source".as_ref(),
            base.as_os_str(),
            "--fail-on-opaque".as_ref(),
        ]);
        if !result.status.success() {
            failures.push(format!(
                "{build}/{label}: strict export refused: {}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            ));
        }
        let actual = read_tree(out);
        let differences: Vec<_> = reference
            .keys()
            .chain(actual.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|name| reference.get(*name) != actual.get(*name))
            .cloned()
            .collect();
        let exact = reference
            .iter()
            .filter(|(name, bytes)| actual.get(*name) == Some(*bytes))
            .count();
        println!(
            "{build}/{label}: {exact}/{} files exact, {} differing/missing/extra",
            reference.len(),
            differences.len()
        );
        if !differences.is_empty() {
            failures.push(format!("{build}/{label}: {differences:?}"));
        }
    }

    fn mutation(path: &Path, before: &str, after: &str) {
        let source = fs::read_to_string(path).unwrap();
        assert_eq!(
            source.matches(before).count(),
            1,
            "{}: exact mutation",
            path.display()
        );
        fs::write(path, source.replace(before, after)).unwrap();
    }

    let mut failures = Vec::new();
    for build in ["8.3.27.2214", "8.5.1.1150", "8.5.1.1529"] {
        let set = coverage_root()
            .join(build)
            .join("extensions/combined-real-world");
        let native = set.join("native/CovCombined");
        let base = set.join("input/base");
        let manifest: Value =
            serde_json::from_slice(&fs::read(set.join("manifest.json")).unwrap()).unwrap();
        let variant = &manifest["variants"][0];
        let reference = read_tree(&native);
        assert_eq!(reference.len(), variant["files"].as_array().unwrap().len());
        assert_eq!(reference.len(), 55, "complete extension witness");
        let temp = TempDirectory::new();
        let bytes =
            decode_base64(&fs::read(set.join(variant["file"]["path"].as_str().unwrap())).unwrap());
        assert_eq!(
            sha256_hex(&bytes),
            variant["file"]["decoded_sha256"].as_str().unwrap()
        );
        let cfe = temp.0.join("native.cfe");
        fs::write(&cfe, bytes).unwrap();
        strict_export(
            &cfe,
            &temp.0.join("native-export"),
            &base,
            build,
            &reference,
            &mut failures,
            "native-cfe",
        );

        // The raw regression witness differs only in the two natively
        // normalized forms of the source and the external types' names.
        let raw = temp.0.join("raw");
        copy_tree(&native, &raw);
        mutation(
            &raw.join("Documents/Cov_AliasDocument.xml"),
            "<v8:Type>cfg:CatalogRef.CovAdoptedType</v8:Type>",
            "<v8:Type xmlns:d5p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d5p1:CatalogRef.CovAdoptedType</v8:Type>",
        );
        mutation(
            &raw.join("InformationRegisters/Cov_ReductionMissing.xml"),
            "\t\t\t\t\t<TypeReductionMode>TransformValues</TypeReductionMode>\r\n",
            "",
        );
        // The fixture holds two external types; use their stored UUIDs rather
        // than inventing identifiers for the input XML.
        let path = raw.join("Catalogs/Cov_ExternalRefs.xml");
        let source = fs::read_to_string(&path).unwrap();
        let ids: Vec<_> = source
            .split("<v8:TypeId>")
            .skip(1)
            .filter_map(|part| part.split_once("</v8:TypeId>").map(|(id, _)| id.to_owned()))
            .collect();
        assert_eq!(ids.len(), 2, "external-type reference witnesses");
        for (id, name) in ids
            .iter()
            .zip(["CatalogRef.CovExternalCatalog", "EnumRef.CovExternalEnum"])
        {
            mutation(
                &path,
                &format!("<v8:TypeId>{id}</v8:TypeId>"),
                &format!("<v8:Type>cfg:{name}</v8:Type>"),
            );
        }
        // Absence of base context still must not publish an invented extension.
        let without_base = temp.0.join("no-base.cfe");
        let result = ibcmd_rs(&[
            "cf".as_ref(),
            "bootstrap".as_ref(),
            raw.as_os_str(),
            without_base.as_os_str(),
            "--platform".as_ref(),
            build.as_ref(),
        ]);
        assert!(
            !result.status.success() && !without_base.exists(),
            "{build}: base-dependent source must refuse without base context"
        );

        for (label, source) in [("canonical", native.clone()), ("raw", raw)] {
            let artifact = temp.0.join(format!("{label}.cfe"));
            let result = ibcmd_rs(&[
                "cf".as_ref(),
                "bootstrap".as_ref(),
                source.as_os_str(),
                artifact.as_os_str(),
                "--platform".as_ref(),
                build.as_ref(),
                "--base-source".as_ref(),
                base.as_os_str(),
            ]);
            if !result.status.success() {
                assert!(
                    !artifact.exists(),
                    "{build}/{label}: refusal published a CFE"
                );
                failures.push(format!(
                    "{build}/{label}: {}{}",
                    String::from_utf8_lossy(&result.stdout),
                    String::from_utf8_lossy(&result.stderr)
                ));
                continue;
            }
            assert!(artifact.is_file());
            strict_export(
                &artifact,
                &temp.0.join(format!("{label}-export")),
                &base,
                build,
                &reference,
                &mut failures,
                label,
            );
        }
    }
    assert!(
        failures.is_empty(),
        "extension coverage regressed:\n{}",
        failures.join("\n")
    );
}

const EXTERNAL_ENUM_VALUE: &str = "4ec2a254-dd56-4cd7-9c46-54de26f93001";

fn prepare_external_enum_value(set: &Path, base: &Path, input: &Path) {
    copy_tree(&set.join("input/base"), base);
    copy_tree(&set.join("native/CovCombined"), input);
    let value = base.join("Enums/CovExternalEnum.xml");
    let source = fs::read_to_string(&value).unwrap();
    assert_eq!(source.matches("<ChildObjects/>").count(), 1);
    let children = format!(
        "<ChildObjects>\r\n\t\t\t<EnumValue uuid=\"{EXTERNAL_ENUM_VALUE}\">\r\n\
         \t\t\t\t<Properties>\r\n\t\t\t\t\t<Name>ExternalValue</Name>\r\n\
         \t\t\t\t\t<Synonym/>\r\n\t\t\t\t\t<Comment/>\r\n\t\t\t\t\t<Color>auto</Color>\r\n\
         \t\t\t\t</Properties>\r\n\t\t\t</EnumValue>\r\n\t\t</ChildObjects>"
    );
    fs::write(value, source.replace("<ChildObjects/>", &children)).unwrap();
    reference_external_enum_value(input);
}

fn reference_external_enum_value(input: &Path) {
    let catalog = input.join("Catalogs/Cov_ExternalRefs.xml");
    let source = fs::read_to_string(&catalog).unwrap();
    assert_eq!(source.matches("Enum.CovExternalEnum.EmptyRef").count(), 1);
    fs::write(
        catalog,
        source.replace(
            "Enum.CovExternalEnum.EmptyRef",
            "Enum.CovExternalEnum.EnumValue.ExternalValue",
        ),
    )
    .unwrap();
}

// Include service files such as ConfigDumpInfo.xml, which the native
// source comparison deliberately skips.
fn extension_snapshot(root: &Path) -> BTreeMap<PathBuf, String> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|entry| entry.file_type().is_file())
        .map(|entry| {
            let path = entry.path().strip_prefix(root).unwrap().to_owned();
            (path, sha256_hex(&fs::read(entry.path()).unwrap()))
        })
        .collect()
}

#[test]
fn unavailable_named_enum_value_refuses_extension_bootstrap() {
    for build in ["8.3.27.2214", "8.5.1.1150", "8.5.1.1529"] {
        let set = coverage_root()
            .join(build)
            .join("extensions/combined-real-world");
        let temp = TempDirectory::new();
        let input = temp.0.join("input");
        copy_tree(&set.join("input/base"), &temp.0.join("base"));
        copy_tree(&set.join("native/CovCombined"), &input);
        // Keep the actual enum type, but do not add ExternalValue to the base.
        reference_external_enum_value(&input);
        fs::write(temp.0.join("keep.txt"), "retain me").unwrap();
        let before = extension_snapshot(&temp.0);
        let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .current_dir(&temp.0)
            .args(["--telemetry", "cf", "bootstrap", "input", "out.cfe"])
            .args(["--platform", build, "--base-source", "base"])
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(2), "{build}: {result:?}");
        assert_eq!(extension_snapshot(&temp.0), before, "{build}");
        let failure: Value = serde_json::from_slice(&result.stderr).unwrap();
        let errors = failure["errors"].as_array().unwrap();
        assert_eq!(errors[0]["code"], "extension_compile_failed");
        assert!(
            errors.iter().any(|error| {
                error["code"] == "extension_row_compile_failed"
                    && error["element"] == "Catalogs/Cov_ExternalRefs.xml"
                    && error["message"].as_str().is_some_and(|s| {
                        s.contains(
                            "unknown enum value Enum.CovExternalEnum.EnumValue.ExternalValue",
                        )
                    })
            }),
            "{build}: {failure}"
        );
    }
}

#[test]
fn foreign_base_enum_preserves_previous_extension_export() {
    const BUILD: &str = "8.3.27.2214";
    let set = coverage_root()
        .join(BUILD)
        .join("extensions/combined-real-world");
    let temp = TempDirectory::new();
    let input = temp.0.join("input");
    let output = temp.0.join("export");
    prepare_external_enum_value(&set, &temp.0.join("a"), &input);

    // In B the value UUID identifies the enum itself.
    let other = temp.0.join("b");
    copy_tree(&set.join("input/base"), &other);
    let path = other.join("Enums/CovExternalEnum.xml");
    let source = fs::read_to_string(&path).unwrap();
    let (prefix, rest) = source.split_once("<Enum uuid=\"").unwrap();
    let (_, suffix) = rest.split_once('"').unwrap();
    fs::write(
        path,
        format!("{prefix}<Enum uuid=\"{EXTERNAL_ENUM_VALUE}\"{suffix}"),
    )
    .unwrap();

    let run = |base: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .current_dir(&temp.0)
            .args(["--telemetry", "cf"])
            .args(args)
            .args(["--platform", BUILD, "--base-source", base])
            .output()
            .unwrap()
    };
    let built = run("a", &["bootstrap", "input", "out.cfe"]);
    assert!(built.status.success(), "{built:?}");
    let first = run("a", &["export", "out.cfe", "export", "--fail-on-opaque"]);
    assert!(first.status.success(), "{first:?}");
    let expected = read_tree(&input);
    assert_eq!(expected.len(), 55);
    assert_eq!(
        compare_complete_tree(&expected, &read_tree(&output)),
        Verdict::Equal
    );
    fs::create_dir(output.join(".user")).unwrap();
    fs::write(output.join(".user/notes.txt"), "retain me").unwrap();
    fs::write(output.join("keep.txt"), "retain this too").unwrap();
    let snapshot = || extension_snapshot(&temp.0);
    let before = snapshot();

    let reason = format!(
        "base configuration value {EXTERNAL_ENUM_VALUE} does not belong to Enum.CovExternalEnum"
    );
    for strict in [false, true] {
        let mut export = vec!["export", "out.cfe", "export", "--overwrite"];
        if strict {
            export.push("--fail-on-opaque");
        }
        let rejected = run("b", &export);
        assert_eq!(rejected.status.code(), Some(2), "{export:?}: {rejected:?}");
        assert_eq!(snapshot(), before, "{export:?}");
        let failure: Value = serde_json::from_slice(&rejected.stderr).unwrap();
        assert_eq!(failure["errors"][0]["code"], "export_failed");
        let message = failure["errors"][0]["message"].as_str().unwrap();
        assert!(message.contains(&reason), "{message}");
    }
}

#[test]
fn nonempty_enum_value_from_main_configuration_round_trips() {
    // This is a generated variant of the public fixture, not a newly claimed
    // native measurement. The type and owner UUID remain the proven external
    // enum; add a separate value to that enum in the read-only base context.
    for build in ["8.3.27.2214", "8.5.1.1150", "8.5.1.1529"] {
        let set = coverage_root()
            .join(build)
            .join("extensions/combined-real-world");
        let temp = TempDirectory::new();
        let base = temp.0.join("base");
        let input = temp.0.join("input");
        prepare_external_enum_value(&set, &base, &input);
        let cfe = temp.0.join("out.cfe");
        let result = ibcmd_rs(&[
            "cf".as_ref(),
            "bootstrap".as_ref(),
            input.as_os_str(),
            cfe.as_os_str(),
            "--platform".as_ref(),
            build.as_ref(),
            "--base-source".as_ref(),
            base.as_os_str(),
        ]);
        assert!(
            result.status.success(),
            "{build}: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let output = temp.0.join("export");
        let result = ibcmd_rs(&[
            "cf".as_ref(),
            "export".as_ref(),
            cfe.as_os_str(),
            output.as_os_str(),
            "--platform".as_ref(),
            build.as_ref(),
            "--base-source".as_ref(),
            base.as_os_str(),
            "--fail-on-opaque".as_ref(),
        ]);
        assert!(
            result.status.success(),
            "{build}: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        let expected = read_tree(&input);
        let actual = read_tree(&output);
        assert_eq!(
            expected.keys().collect::<Vec<_>>(),
            actual.keys().collect::<Vec<_>>(),
            "{build}: whole tree inventory"
        );
        let differences: Vec<_> = expected
            .keys()
            .filter(|name| expected.get(*name) != actual.get(*name))
            .collect();
        assert!(differences.is_empty(), "{build}: {differences:?}");
    }
}

// Combined configurations may refuse an unrelated object before a file
// database is written. Keep the two #679 class sets on that route as well.
#[test]
fn modern_chart_and_spreadsheet_sets_round_trip_through_file_infobase() {
    for set in ["corpus-chart-settings", "corpus-modern-spreadsheet"] {
        let source = coverage_root().join("8.5.1.1529").join(set).join("native");
        let work = TempDirectory::new();
        let actual = through_file_infobase("8.5.1.1529", &source, &work.0)
            .unwrap_or_else(|errors| panic!("{set}: {errors:?}"));
        let expected = read_tree(&source);
        assert_eq!(
            actual.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>(),
            "{set}"
        );
        for (path, bytes) in expected {
            assert!(actual[&path] == bytes, "{set}/{path} differs");
        }
    }
}

#[test]
fn round_trip_expectations_fail_on_regressions_and_report_fixes() {
    let equal = |name: &str| (name.to_owned(), (Verdict::Equal, None));
    let different = |name: &str, first: &str| {
        (
            name.to_owned(),
            (Verdict::Different(first.to_owned()), None),
        )
    };
    let refused = |files: &[(&str, &str)]| {
        Outcome::Refused(
            files
                .iter()
                .map(|(file, reason)| (file.to_string(), reason.to_string()))
                .collect(),
        )
    };
    let measured = BTreeMap::from([
        (
            (Route::CfBootstrap, "p/a".to_owned()),
            Outcome::Compared(BTreeMap::from([
                equal("Same"),
                equal("Fixed"),
                different("Broken", "Broken.xml (1 bytes, native 2)"),
                different("Known", "Known/Form.xml (3 bytes, native 4)"),
                different("Moved", "Moved.xml (not written)"),
                (
                    "Crashed".to_owned(),
                    (Verdict::Refused, Some("*".to_owned())),
                ),
                ("Skipped".to_owned(), (Verdict::PlatformRefused, None)),
            ])),
        ),
        (
            (Route::CfBootstrap, "p/b".to_owned()),
            refused(&[
                ("Known.xml", "listed"),
                ("Changed.xml", "a new message"),
                ("New.xml", "a new refusal"),
            ]),
        ),
        (
            (Route::CfBootstrap, "p/d".to_owned()),
            Outcome::Compared(BTreeMap::from([
                equal("Healed"),
                different("Still", "Still.xml (5 bytes, native 6)"),
            ])),
        ),
        (
            (Route::FileInfobase, "p/a".to_owned()),
            refused(&[("*", "import failed")]),
        ),
    ]);
    let expected = serde_json::json!({
        "xml-cf-xml": {
            "p/a": {"gaps": {
                "Fixed": "#1: Fixed.xml differs",
                "Gone": "#2: Gone.xml differs",
                "Known": "#3: Known/Form.xml differs",
                "Moved": "#4: Moved.xml differs",
                "Crashed": "#5: refused: Crashed.xml"
            }},
            "p/b": {"refused": {
                "Known.xml": "#6: listed",
                "Changed.xml": "#7: the old message",
                "Healed.xml": "#8: gone"
            }},
            "p/c": {"refused": {"*": "#9: anything"}},
            "p/d": {"refused": {"Still.xml": "#10: still refused"}}
        },
        "xml-file-infobase-xml": {}
    });
    let report = check(&measured, &expected);
    assert_eq!(
        report.regressions,
        [
            "xml-cf-xml p/a: Broken does not round-trip: Broken.xml differs",
            "xml-cf-xml p/a: Crashed does not round-trip another way: refused: * (listed: refused: Crashed.xml)",
            "xml-cf-xml p/a: Moved does not round-trip another way: Moved.xml not written (listed: Moved.xml differs)",
            "xml-cf-xml p/a: gaps name Gone, which the set does not have",
            "xml-cf-xml p/b: Changed.xml is refused for another reason: a new message (listed: the old message)",
            "xml-cf-xml p/b: New.xml is refused and not listed: a new refusal",
            "xml-cf-xml p/d: Still does not round-trip: Still.xml differs",
            "xml-cf-xml: p/c is listed but was not measured on this route",
            "xml-file-infobase-xml p/a: * is refused and not listed: import failed",
        ]
    );
    for line in [
        "xml-cf-xml p/a: still known gap: Known (#3: Known/Form.xml differs)",
        "xml-cf-xml p/b: still known refusal: Known.xml (#6: listed)",
        "xml-cf-xml p/a: newly equal (remove from gaps): Fixed (#1: Fixed.xml differs)",
        "xml-cf-xml p/b: no longer refused (remove from refused): Healed.xml (#8: gone)",
        "xml-cf-xml p/d: no longer refused (replace refused with its gaps)",
        "xml-cf-xml: sets 3, refused 1; variants compared 8, equal 3, listed gaps 1",
    ] {
        assert!(
            report
                .known
                .iter()
                .chain(&report.resolved)
                .chain(&report.summary)
                .any(|reported| reported == line),
            "{line}\n{:#?}",
            report.json()
        );
    }
}

#[test]
fn refusals_are_split_into_the_files_they_name() {
    #[cfg(unix)]
    use std::os::unix::process::ExitStatusExt;
    #[cfg(windows)]
    use std::os::windows::process::ExitStatusExt;
    let output = |stdout: &str, stderr: &str| Output {
        status: std::process::ExitStatus::from_raw(1),
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
    };
    let template = coverage_root()
        .join("8.5.1.1150")
        .join("combined")
        .join("native")
        .join("CommonTemplates")
        .join("T.xml");
    let bootstrap = serde_json::json!({"errors": [{"message": format!(
        "2 rows of the tree cannot be compiled without a base:\nA/B.xml descriptor 1: first\nA/B.xml kind body 2: second\nConfiguration.xml kind body : failed to pack {} here",
        template.display()
    )}]});
    assert_eq!(
        refused_files(&output(&bootstrap.to_string(), "")),
        BTreeMap::from([
            ("A/B.xml".to_owned(), "first".to_owned()),
            (
                "Configuration.xml".to_owned(),
                "failed to pack CommonTemplates/T.xml here".to_owned()
            ),
        ])
    );
    let import = format!(
        "[INFO] start\n[ERROR] 1 rows of the tree cannot be compiled without a base:\n[ERROR] C/D.xml descriptor 3: fourth\n[ERROR] {IMPORT_FAILED}\n"
    );
    assert_eq!(
        refused_files(&output("", &import)),
        BTreeMap::from([("C/D.xml".to_owned(), "fourth".to_owned())])
    );
    // A line that names no file is kept beside the files of a known refusal.
    assert_eq!(
        refused_files(&output(
            "",
            &format!(
                "[ERROR] C/D.xml descriptor 3: fourth\n[ERROR] disk full\n[ERROR] {IMPORT_FAILED}\n"
            )
        )),
        BTreeMap::from([
            ("*".to_owned(), "disk full".to_owned()),
            ("C/D.xml".to_owned(), "fourth".to_owned()),
        ])
    );
    assert_eq!(
        refused_files(&output("", "[ERROR] disk full\n")),
        BTreeMap::from([("*".to_owned(), "disk full".to_owned())])
    );
    assert_eq!(
        gap_detail(
            &Verdict::Different("A/B.xml (not written by the platform)".into()),
            None
        ),
        "A/B.xml not written by the platform"
    );
    assert_eq!(gap_detail(&Verdict::Refused, None), "refused: *");
    // Either separator, and the verbatim prefix of a canonical Windows path,
    // name the same corpus file.
    let root = coverage_root().to_string_lossy().replace('\\', "/");
    for spelling in [
        root.clone(),
        root.replace('/', "\\"),
        format!(r"\\?\{}", root.replace('/', "\\")),
    ] {
        assert_eq!(
            normalized(&format!(
                "failed to compile {spelling}/8.5.1.1529/corpus-x/native/CommonForms/F/Ext/Form.xml: no"
            )),
            "failed to compile CommonForms/F/Ext/Form.xml: no"
        );
    }
}

#[test]
fn legacy_enum_standard_attribute_without_reduction_mode_uses_native_defaults() {
    let build = "8.3.27.2214";
    let set = coverage_root()
        .join(build)
        .join("extensions/combined-real-world");
    let native = set.join("native/CovCombined");
    let base = set.join("input/base");
    let temp = TempDirectory::new();
    let source = temp.0.join("source");
    copy_tree(&native, &source);

    let path = source.join("Enums/Cov_Provider.xml");
    let contents = fs::read_to_string(&path).unwrap();
    let default = "\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n";
    assert_eq!(contents.matches(default).count(), 2);
    fs::write(&path, contents.replace(default, "")).unwrap();

    let artifact = temp.0.join("result.cfe");
    let result = ibcmd_rs(&[
        "cf".as_ref(),
        "bootstrap".as_ref(),
        source.as_os_str(),
        artifact.as_os_str(),
        "--platform".as_ref(),
        build.as_ref(),
        "--base-source".as_ref(),
        base.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let result =
        cf_export_with_base(&artifact, &temp.0.join("export"), "2.20", Some(&base)).unwrap();
    assert!(result.refusal.is_none(), "{:?}", result.refusal);
    assert_eq!(
        result.files.get("Enums/Cov_Provider.xml"),
        read_tree(&native).get("Enums/Cov_Provider.xml")
    );

    let invalid = fs::read_to_string(native.join("Enums/Cov_Provider.xml"))
        .unwrap()
        .replacen(
            "<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>",
            "<xr:TypeReductionMode>Unrecognized</xr:TypeReductionMode>",
            1,
        );
    fs::write(&path, invalid).unwrap();
    let rejected = temp.0.join("invalid.cfe");
    let result = ibcmd_rs(&[
        "cf".as_ref(),
        "bootstrap".as_ref(),
        source.as_os_str(),
        rejected.as_os_str(),
        "--platform".as_ref(),
        build.as_ref(),
        "--base-source".as_ref(),
        base.as_os_str(),
    ]);
    assert!(
        !result.status.success() && !rejected.exists(),
        "invalid modes must be rejected before publication"
    );
}

#[test]
fn legacy_catalog_standard_attributes_without_reduction_mode_match_native_defaults() {
    let build = "8.3.27.2214";
    let set = coverage_root()
        .join(build)
        .join("extensions/combined-real-world");
    let native = set.join("native/CovCombined");
    let base = set.join("input/base");
    let temp = TempDirectory::new();
    let source = temp.0.join("source");
    copy_tree(&native, &source);
    let path = source.join("Catalogs/Cov_Connections.xml");
    let contents = fs::read_to_string(&path).unwrap();
    let default = "\t\t\t\t\t<xr:TypeReductionMode>TransformValues</xr:TypeReductionMode>\r\n";
    let owner = "\t\t\t\t\t<xr:TypeReductionMode>Deny</xr:TypeReductionMode>\r\n";
    assert_eq!(contents.matches(default).count(), 8);
    assert_eq!(contents.matches(owner).count(), 1);
    fs::write(&path, contents.replace(default, "").replace(owner, "")).unwrap();
    let artifact = temp.0.join("result.cfe");
    let result = ibcmd_rs(&[
        "cf".as_ref(),
        "bootstrap".as_ref(),
        source.as_os_str(),
        artifact.as_os_str(),
        "--platform".as_ref(),
        build.as_ref(),
        "--base-source".as_ref(),
        base.as_os_str(),
    ]);
    assert!(
        result.status.success(),
        "{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let result =
        cf_export_with_base(&artifact, &temp.0.join("export"), "2.20", Some(&base)).unwrap();
    assert!(result.refusal.is_none(), "{:?}", result.refusal);
    assert_eq!(
        result.files.get("Catalogs/Cov_Connections.xml"),
        read_tree(&native).get("Catalogs/Cov_Connections.xml")
    );
}

include!("common/extension_plan.rs");

fn strict_model_trials(selection: &[&str]) {
    let scratch = TempDirectory::new();
    let output = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .args([
            "-B",
            "tools/coverage/measure_edt.py",
            "--exe",
            env!("CARGO_BIN_EXE_ibcmd-rs"),
        ])
        .arg("--temp")
        .arg(&scratch.0)
        .arg("--report")
        .arg(scratch.0.join("trials.jsonl"))
        .args(["--strict", "--routes", "cf", "file", "cfe"])
        .args(selection)
        .env("IBCMD_RS_REPORT_ISSUE", "0")
        .env("IBCMD_RS_TELEMETRY", "0")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn form_body_representation_must_match_the_descriptor() {
    for build in ["8.3.27.2214", "8.5.1.1150"] {
        let temp = TempDirectory::new();
        let source = temp.0.join("src");
        copy_tree(
            &coverage_root()
                .join(build)
                .join("corpus-dynamic-list-table-values/native"),
            &source,
        );
        let descriptor = source.join("CommonForms/CovDynamicTableFolders.xml");
        let layout = descriptor.with_extension("").join("Ext/Form.xml");
        let binary = layout.with_extension("bin");
        let managed = fs::read_to_string(&descriptor).unwrap();
        let ordinary = managed.replace(
            "<FormType>Managed</FormType>",
            "<FormType>Ordinary</FormType>",
        );
        assert_ne!(ordinary, managed);
        let archive = temp.0.join("conflict.cf");
        let reject = |hint: &str| {
            let output = ibcmd_rs(&[
                "cf".as_ref(),
                "bootstrap".as_ref(),
                "--platform".as_ref(),
                build.as_ref(),
                source.as_os_str(),
                archive.as_os_str(),
            ]);
            assert!(!output.status.success(), "{build} accepted {hint}");
            assert!(!archive.exists(), "{build} published {hint}");
            let diagnostics = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
            assert!(diagnostics.contains(hint), "{build}: {diagnostics}");
            assert!(!diagnostics.contains("private-layout-bytes"));
        };
        let unknown = managed.replace(
            "<FormType>Managed</FormType>",
            "<FormType>private-layout-bytes</FormType>",
        );
        fs::write(&descriptor, unknown).unwrap();
        reject("FormType");
        fs::write(&descriptor, &ordinary).unwrap();
        reject("FormType");
        fs::write(&descriptor, &managed).unwrap();
        fs::write(&binary, b"private-layout-bytes").unwrap();
        reject("Form.bin");
        fs::remove_file(&layout).unwrap();
        reject("FormType");

        fs::write(&descriptor, &ordinary).unwrap();
        let module = layout.with_extension("").join("Module.bsl");
        fs::create_dir_all(module.parent().unwrap()).unwrap();
        fs::write(&module, b"// private-layout-bytes").unwrap();
        reject("Form.bin");
        fs::remove_file(&module).unwrap();

        let picture = layout.with_extension("").join("Items/Probe/Picture.png");
        fs::create_dir_all(picture.parent().unwrap()).unwrap();
        fs::write(&picture, b"private-layout-bytes").unwrap();
        reject("Items");
        fs::remove_file(&binary).unwrap();
        fs::write(&descriptor, &managed).unwrap();
        reject("Items");
        fs::remove_file(&picture).unwrap();
        fs::write(&descriptor, &ordinary).unwrap();
        fs::write(&binary, b"private-layout-bytes").unwrap();

        // An ordinary body is opaque. The same bytes must survive when its
        // descriptor and the available files agree.
        let tree = through_cf(&source, &archive, false, build, None).unwrap();
        assert_eq!(
            tree["CommonForms/CovDynamicTableFolders/Ext/Form.bin"],
            b"private-layout-bytes"
        );
        assert!(!tree.contains_key("CommonForms/CovDynamicTableFolders/Ext/Form.xml"));
    }
}

#[test]
fn template_profile_model_trials() {
    strict_model_trials(&[
        "--group",
        "assets",
        "--controls-only",
        "--prefix",
        "dcs-profile-",
        "sheet-",
        "report-schema",
    ]);
}

#[test]
fn resource_profile_model_trials() {
    strict_model_trials(&[
        "--group",
        "resources",
        "--controls-only",
        "--prefix",
        "picture-",
        "style-",
        "command-",
        "attribute-",
        "marking-",
        "binding-CalendarField",
        "binding-PeriodField",
        "binding-TrackBarField",
        "binding-ProgressBarField",
        "binding-TextDocumentField",
    ]);
}

#[test]
fn form_profile_model_trials() {
    strict_model_trials(&[
        "--group",
        "probes",
        "--controls-only",
        "--only",
        "Form.Button.commandUniqueness=false",
        "Form.Button.pictureLocation=Right",
        "Form.Button.representationInContextMenu=OnlyInContextMenu",
        "Form.Button.shape=Oval",
        "Form.CheckBoxField.threeState=true",
        "Form.CalendarField.calendarNavigation=false",
        "Form.CalendarField.enableStartDrag=true",
        "Form.FormattedDocumentField.output=Disable",
        "Form.InputField.allowMultipleValuesDuplicates=true",
        "Form.ProgressBarField.orientation=Vertical",
        "Form.ProgressBarField.verticalStretch=true",
        "Form.TextDocumentField.output=Disable",
        "Form.TrackBarField.autoMaxHeight=false",
        "Form.TrackBarField.orientation=Vertical",
        "Form.TrackBarField.verticalStretch=true",
    ]);
}

#[test]
fn dimension_pairwise_model_trials() {
    strict_model_trials(&[
        "--only",
        "minimal-InformationRegister",
        "--pairs",
        "--fields",
        "InformationRegister.Dimension.typeReductionMode",
        "InformationRegister.Dimension.indexing",
        "InformationRegister.Dimension.mainFilter",
        "InformationRegister.Dimension.denyIncompleteValues",
        "InformationRegister.Dimension.fullTextSearch",
        "InformationRegister.Dimension.dataHistory",
    ]);
}

#[test]
fn dimension_type_reduction_domain_round_trips() {
    for build in ["8.3.27.2214", "8.5.1.1150"] {
        let root = coverage_paths::root()
            .join("coverage")
            .join(build)
            .join("corpus-resource-storage/native");
        let temp = TempDirectory::new();
        let input = temp.0.join("input");
        copy_tree(&root, &input);
        let path = input.join("InformationRegisters/CovResourceStorageTemplate.xml");
        let original = fs::read_to_string(&path).unwrap();
        let marker = "<TypeReductionMode>TransformValues</TypeReductionMode>";
        assert_eq!(original.matches(marker).count(), 1);
        for mode in ["Deny", "DeleteData", "TransformValues", "Unrecognized"] {
            let changed = original.replace(
                marker,
                &format!("<TypeReductionMode>{mode}</TypeReductionMode>"),
            );
            fs::write(&path, changed).unwrap();
            let output = temp.0.join(format!("{mode}.cf"));
            let result = through_cf(&input, &output, false, build, None);
            if mode == "Unrecognized" {
                let errors = result.unwrap_err();
                assert!(
                    errors.values().any(|v| v.contains("TypeReductionMode")),
                    "{build}: {errors:?}"
                );
                assert!(!output.exists());
            } else {
                assert_eq!(result.unwrap(), read_tree(&input), "{build}/{mode}");
            }
        }
    }
}

#[path = "common/coverage_stored_forms.rs"]
mod coverage_stored_forms;
#[path = "common/extension_transitions.rs"]
mod extension_transitions;

fn check_combined_update(owners: &str) {
    for platform in ["8.3.27.2214", "8.5.1.1150", "8.5.1.1529"] {
        let scratch = TempDirectory::new();
        let output = Command::new(if cfg!(windows) { "python" } else { "python3" })
            .args([
                "-B",
                "tools/coverage/check_combined_update.py",
                env!("CARGO_BIN_EXE_ibcmd-rs"),
                platform,
            ])
            .arg(scratch.0.join("upgrade"))
            .arg(owners)
            .env("IBCMD_RS_REPORT_ISSUE", "0")
            .env("IBCMD_RS_TELEMETRY", "0")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{platform}/{owners}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn combined_extension_preserves_the_structural_update_and_report() {
    check_combined_update("same");
}

#[test]
fn combined_extension_round_trips_distinct_attribute_owners_with_shared_uuid() {
    check_combined_update("distinct");
}
