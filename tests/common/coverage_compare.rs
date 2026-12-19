//! Shared native coverage comparison for the full and focused gates.

#[path = "coverage_paths.rs"]
mod coverage_paths;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::Value;
use sha2::{Digest, Sha256};

pub(crate) const DUMP_INFO: &str = "ConfigDumpInfo.xml";

pub(crate) struct TempDirectory(pub(crate) PathBuf);

impl TempDirectory {
    pub(crate) fn new() -> Self {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = format!(
            "{}-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let path =
            std::env::temp_dir().join(format!("ibcmd-rs-coverage-{}-{nonce}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn decode_base64(source: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let (mut buffer, mut bits) = (0_u32, 0_u8);
    for &byte in source {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => panic!("invalid Base64 byte 0x{byte:02x}"),
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 0xff) as u8);
            buffer &= (1_u32 << bits) - 1;
        }
    }
    output
}

/// File names as the platform composes them: `й`/`ё` may come decomposed from
/// some file systems.
pub(crate) fn compose(path: &str) -> String {
    path.replace("и\u{306}", "й")
        .replace("И\u{306}", "Й")
        .replace("е\u{308}", "ё")
        .replace("Е\u{308}", "Ё")
}

pub(crate) fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(root: &Path, current: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(root, &path, files);
            } else if path.file_name().is_some_and(|name| name != DUMP_INFO) {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(compose(&relative), fs::read(&path).unwrap());
            }
        }
    }
    let mut files = BTreeMap::new();
    if root.is_dir() {
        visit(root, root, &mut files);
    }
    files
}

/// Every directory under the pinned corpus with a `manifest.json`:
/// `<platform>/<class>/`, `<platform>/external/<set>/`, `<platform>/extensions/<set>/`.
pub(crate) fn coverage_sets() -> Vec<PathBuf> {
    fn visit(dir: &Path, sets: &mut Vec<PathBuf>) {
        if dir.join("manifest.json").is_file() {
            sets.push(dir.to_path_buf());
            return;
        }
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, sets);
            }
        }
    }
    let mut sets = Vec::new();
    visit(&coverage_paths::root().join("coverage"), &mut sets);
    sets.sort();
    sets
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Equal,
    Different(String),
    Refused,
    PlatformRefused,
}

#[derive(Debug)]
pub(crate) struct Exported {
    pub(crate) files: BTreeMap<String, Vec<u8>>,
    pub(crate) refusal: Option<String>,
}

/// Exports `file` with ibcmd-rs into `out`; the tree, or the command's last
/// stderr line when it refuses.
pub(crate) fn cf_export(file: &Path, out: &Path, source_version: &str) -> Result<Exported, String> {
    cf_export_with_base(file, out, source_version, None)
}

/// The native CFE of the real-world extension retains external type UUIDs,
/// but not the names of main-configuration objects. Its public fixture
/// includes the separately proven main XML tree used by the native writer.
pub(crate) fn extension_base_source(set: &Path) -> Option<PathBuf> {
    (set.file_name().and_then(|name| name.to_str()) == Some("combined-real-world"))
        .then(|| set.join("input/base"))
}

pub(crate) fn cf_export_with_base(
    file: &Path,
    out: &Path,
    source_version: &str,
    base_source: Option<&Path>,
) -> Result<Exported, String> {
    cf_export_with_selector(file, out, ["--source-version", source_version], base_source)
}

pub(crate) fn cf_export_with_selector(
    file: &Path,
    out: &Path,
    selector: [&str; 2],
    base_source: Option<&Path>,
) -> Result<Exported, String> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
    command
        .args(["cf", "export"])
        .arg(file)
        .arg(out)
        .args(selector)
        .env("PATH", "")
        .env("IBCMD_RS_REPORT_ISSUE", "0")
        .env("IBCMD_RS_TELEMETRY", "0");
    if let Some(base) = base_source {
        command.arg("--base-source").arg(base);
    }
    let export = command.output().unwrap();
    export_result(export.status.success(), &export.stdout, &export.stderr, out)
}

pub(crate) fn export_result(
    success: bool,
    stdout: &[u8],
    stderr: &[u8],
    out: &Path,
) -> Result<Exported, String> {
    if success {
        return Ok(Exported {
            files: read_tree(out),
            refusal: None,
        });
    }
    // The command reports its refusal as JSON on one of its streams.
    let report = [stdout, stderr].into_iter().find_map(|stream| {
        let text = String::from_utf8_lossy(stream);
        serde_json::from_str::<Value>(&text[text.find('{')?..]).ok()
    });
    let first = report
        .as_ref()
        .and_then(|report| report["errors"].get(0))
        .map(|error| {
            format!(
                "{}: {}",
                error["code"].as_str().unwrap_or("error"),
                error["message"].as_str().unwrap_or_default()
            )
        });
    let message = first.unwrap_or_else(|| {
        String::from_utf8_lossy(stderr)
            .lines()
            .last()
            .unwrap_or_default()
            .to_owned()
    });
    // Only a typed per-entry refusal can leave independently comparable
    // sibling objects. Malformed input, I/O errors and unknown exits retain
    // the command-level refusal; an empty tree proves nothing.
    let per_entry = report
        .as_ref()
        .and_then(|report| report["errors"].as_array())
        .is_some_and(|errors| {
            !errors.is_empty()
                && errors
                    .iter()
                    .all(|error| error["code"] == "entry_export_failed")
        });
    if per_entry && out.is_dir() {
        let files = read_tree(out);
        if !files.is_empty() {
            return Ok(Exported {
                files,
                refusal: Some(message),
            });
        }
    }
    Err(message)
}

/// The verdict of one variant: its native files against ours, plus any file
/// we write for it that the platform does not.
pub(crate) fn compare(
    variant: &Value,
    native: &BTreeMap<String, Vec<u8>>,
    ours: &BTreeMap<String, Vec<u8>>,
    own: &[String],
    claimed: &mut BTreeSet<String>,
    name: &str,
) -> Verdict {
    let mut verdict = Verdict::Equal;
    let mut mine = BTreeSet::new();
    for file in variant["files"].as_array().unwrap() {
        let path = compose(file["path"].as_str().unwrap());
        claimed.insert(path.clone());
        mine.insert(path.clone());
        let expected = native
            .get(&path)
            .unwrap_or_else(|| panic!("{name}: native/{path} is missing"));
        assert_eq!(
            sha256_hex(expected),
            file["sha256"].as_str().unwrap(),
            "{name}: native/{path} does not match the manifest"
        );
        if ours.get(&path) != Some(expected) && verdict == Verdict::Equal {
            verdict = Verdict::Different(match ours.get(&path) {
                Some(actual) => {
                    format!("{path} ({} bytes, native {})", actual.len(), expected.len())
                }
                None => format!("{path} (not written)"),
            });
        }
    }
    if verdict == Verdict::Equal
        && let Some(extra) = ours.keys().find(|path| {
            !mine.contains(*path)
                && own.iter().any(|own| {
                    path.as_str() == format!("{own}.xml") || path.starts_with(&format!("{own}/"))
                })
        })
    {
        verdict = Verdict::Different(format!("{extra} (not written by the platform)"));
    }
    verdict
}
