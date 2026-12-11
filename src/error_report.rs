//! Opt-in diagnostic error reporting (`--report-issue` / `IBCMD_RS_REPORT_ISSUE=1`).
//!
//! Disabled by default: when off, no diagnostic files are written and no
//! network connections are opened. When explicitly enabled and a command fails
//! (error, non-zero exit code, or panic), this module collects sanitized
//! environment and 1C metadata context, writes a local Markdown report, submits
//! the JSON payload to the configured intake endpoint to create or deduplicate
//! a GitHub Issue, and falls back to a pre-filled GitHub Issue URL if the
//! endpoint is unreachable or disabled (`--report-endpoint local`).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Default HTTPS intake endpoint that creates/deduplicates GitHub Issues.
pub const DEFAULT_REPORT_ENDPOINT: &str = "https://ibcmd-report.187-127-253-142.sslip.io/v1/report";
/// Fallback pre-filled GitHub Issue URL base.
pub const GITHUB_NEW_ISSUE_URL: &str = "https://github.com/Untru/ibcmd-rs/issues/new";

pub const ENV_REPORT_ISSUE: &str = "IBCMD_RS_REPORT_ISSUE";
pub const ENV_REPORT_ENDPOINT: &str = "IBCMD_RS_REPORT_ENDPOINT";
pub const ENV_REPORT_DIR: &str = "IBCMD_RS_REPORT_DIR";

const MAX_CONFIG_PROBE_BYTES: usize = 256 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_HTTP_RESPONSE_BYTES: usize = 64 * 1024;

/// CLI flags stripped from global argv so they work with every subcommand,
/// including drop-in `infobase` modes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CliReportFlags {
    pub enabled: bool,
    pub endpoint: Option<String>,
    pub report_dir: Option<PathBuf>,
}

/// Resolved runtime configuration for opt-in error reporting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub report_dir: PathBuf,
}

impl Default for ReportConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: DEFAULT_REPORT_ENDPOINT.to_owned(),
            report_dir: std::env::temp_dir(),
        }
    }
}

/// Sanitized 1C-specific technical context attached to an error report.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReportContext {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dbms: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_profile: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compatibility_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extension_purpose: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_kind: Option<String>,
}

/// JSON payload sent to the intake endpoint (schema v1).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ErrorReport {
    pub schema_version: u32,
    pub tool: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub command: String,
    pub argv: Vec<String>,
    pub exit_code: i32,
    pub panic: bool,
    pub error_summary: String,
    pub error_details: String,
    pub context: ReportContext,
    pub fingerprint: String,
}

/// Response returned by the intake endpoint on HTTP 200/201.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct SubmitResponse {
    pub ok: bool,
    pub issue_number: u64,
    pub issue_url: String,
    #[serde(default)]
    pub deduplicated: bool,
}

#[derive(Default)]
struct CapturedError {
    command: Option<String>,
    messages: Vec<String>,
}

fn captured_error_slot() -> &'static Mutex<CapturedError> {
    static SLOT: OnceLock<Mutex<CapturedError>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(CapturedError::default()))
}

/// Records an error message emitted by commands that return numeric exit codes
/// (such as `dropin::run_infobase`) so the top-level reporter can include it.
pub fn record_error(command: Option<&str>, message: &str) {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut guard) = captured_error_slot().lock() {
        if let Some(cmd) = command
            && guard.command.is_none()
        {
            guard.command = Some(cmd.to_owned());
        }
        if guard.messages.len() < 16 {
            guard.messages.push(trimmed.to_owned());
        }
    }
}

/// Takes any error text captured during command execution.
pub fn take_recorded_error() -> Option<(Option<String>, String)> {
    let mut guard = captured_error_slot().lock().ok()?;
    if guard.messages.is_empty() {
        return None;
    }
    let command = guard.command.take();
    let combined = guard.messages.drain(..).collect::<Vec<_>>().join("\n");
    Some((command, combined))
}

/// Strips `--report-issue`, `--report-endpoint[=]<URL>`, and `--report-dir[=]<DIR>`
/// from `raw_args` before `--` so they work uniformly with all subcommands.
pub fn strip_global_report_args(raw_args: Vec<OsString>) -> (Vec<OsString>, CliReportFlags) {
    let mut remaining = Vec::with_capacity(raw_args.len());
    let mut flags = CliReportFlags::default();
    let mut iter = raw_args.into_iter();
    if let Some(program) = iter.next() {
        remaining.push(program);
    }
    let mut passthrough = false;
    while let Some(arg) = iter.next() {
        if passthrough {
            remaining.push(arg);
            continue;
        }
        if arg == "--" {
            passthrough = true;
            remaining.push(arg);
            continue;
        }
        let Some(text) = arg.to_str() else {
            remaining.push(arg);
            continue;
        };
        if text == "--report-issue" {
            flags.enabled = true;
            continue;
        }
        if text == "--report-endpoint" {
            if let Some(value) = iter.next() {
                flags.endpoint = Some(value.to_string_lossy().into_owned());
            }
            continue;
        }
        if let Some(value) = text.strip_prefix("--report-endpoint=") {
            flags.endpoint = Some(value.to_owned());
            continue;
        }
        if text == "--report-dir" {
            if let Some(value) = iter.next() {
                flags.report_dir = Some(PathBuf::from(value));
            }
            continue;
        }
        if let Some(value) = text.strip_prefix("--report-dir=") {
            flags.report_dir = Some(PathBuf::from(value));
            continue;
        }
        remaining.push(arg);
    }
    (remaining, flags)
}

fn parse_env_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// Resolves opt-in reporting configuration: CLI flags > env vars > `ibcmd-rs.toml` > disabled.
pub fn resolve_config(cli: &CliReportFlags) -> ReportConfig {
    let settings = crate::settings::Settings::load(None).ok();

    let env_enabled = std::env::var(ENV_REPORT_ISSUE)
        .ok()
        .and_then(|v| parse_env_bool(&v));
    let file_enabled = settings
        .as_ref()
        .and_then(|s| s.report_issue().map(|sourced| sourced.value));

    let enabled = cli.enabled || env_enabled.or(file_enabled).unwrap_or(false);

    let endpoint = cli
        .endpoint
        .clone()
        .or_else(|| {
            std::env::var(ENV_REPORT_ENDPOINT)
                .ok()
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        })
        .or_else(|| {
            settings
                .as_ref()
                .and_then(|s| s.report_endpoint().map(|sourced| sourced.value))
        })
        .unwrap_or_else(|| DEFAULT_REPORT_ENDPOINT.to_owned());

    let report_dir = cli
        .report_dir
        .clone()
        .or_else(|| {
            std::env::var_os(ENV_REPORT_DIR)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(std::env::temp_dir);

    ReportConfig {
        enabled,
        endpoint,
        report_dir,
    }
}

/// Scrubs credentials, bearer tokens, and GitHub tokens from arbitrary text.
pub fn scrub_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(next) = scrub_prefix_token(rest, "github_pat_")
            .or_else(|| scrub_prefix_token(rest, "ghp_"))
            .or_else(|| scrub_prefix_token(rest, "gho_"))
            .or_else(|| scrub_prefix_token(rest, "ghu_"))
            .or_else(|| scrub_prefix_token(rest, "ghs_"))
        {
            out.push_str("<REDACTED_TOKEN>");
            rest = next;
            continue;
        }
        if rest
            .as_bytes()
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"bearer "))
        {
            out.push_str(&rest[..7]);
            let after = &rest[7..];
            let token_len = after
                .bytes()
                .take_while(|b| !b.is_ascii_whitespace() && !matches!(b, b'"' | b'\'' | b';'))
                .count();
            if token_len >= 8 {
                out.push_str("<REDACTED>");
                rest = &after[token_len..];
                continue;
            }
        }
        if let Some((key_len, after_val)) = scrub_kv_secret(rest) {
            out.push_str(&rest[..key_len]);
            out.push_str("<REDACTED>");
            rest = after_val;
            continue;
        }
        if let Some(after_home) = scrub_user_home_prefix(rest) {
            out.push_str("<USER_HOME>");
            rest = after_home;
            continue;
        }
        let ch = rest.chars().next().expect("non-empty str");
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

fn scrub_user_home_prefix(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    // Windows absolute home path: `C:\Users\<name>`, `C:\\Users\\<name>`, `C:/Users/<name>`
    let after_marker = if bytes.len() >= 10 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let tail = &text[2..];
        strip_ascii_prefix_ignore_case(tail, "\\\\Users\\\\")
            .or_else(|| strip_ascii_prefix_ignore_case(tail, "\\Users\\"))
            .or_else(|| strip_ascii_prefix_ignore_case(tail, "/Users/"))
    } else if text.starts_with("/Users/") {
        Some(&text[7..])
    } else if text.starts_with("/home/") {
        Some(&text[6..])
    } else {
        None
    }?;
    let user_len = after_marker
        .char_indices()
        .take_while(|(_, ch)| {
            !matches!(ch, '\\' | '/' | '"' | '\'' | ';' | ',' | ')' | ']') && !ch.is_whitespace()
        })
        .map(|(idx, ch)| idx + ch.len_utf8())
        .last()?;
    Some(&after_marker[user_len..])
}

fn strip_ascii_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if text.len() >= prefix.len()
        && text.is_char_boundary(prefix.len())
        && text[..prefix.len()].eq_ignore_ascii_case(prefix)
    {
        Some(&text[prefix.len()..])
    } else {
        None
    }
}

fn scrub_prefix_token<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let after = text.strip_prefix(prefix)?;
    let body_len = after
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    (body_len >= 12).then_some(&after[body_len..])
}

fn scrub_kv_secret(text: &str) -> Option<(usize, &str)> {
    const KEYS: &[&str] = &[
        "--db-pwd=",
        "--password=",
        "--pwd=",
        "--token=",
        "--secret=",
        "password=",
        "pwd=",
    ];
    for key in KEYS {
        if text.len() > key.len()
            && text
                .as_bytes()
                .get(..key.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(key.as_bytes()))
        {
            let after = &text[key.len()..];
            let val_len = after
                .bytes()
                .take_while(|b| !b.is_ascii_whitespace() && !matches!(b, b';' | b'"' | b'\''))
                .count();
            if val_len > 0 {
                return Some((key.len(), &after[val_len..]));
            }
        }
    }
    None
}

fn is_secret_flag(flag: &str) -> bool {
    matches!(
        flag.to_ascii_lowercase().as_str(),
        "--db-pwd" | "--password" | "--pwd" | "--token" | "--secret" | "--db-pwd-env"
    )
}

fn named_redaction_flag(flag: &str) -> Option<&'static str> {
    match flag.to_ascii_lowercase().as_str() {
        "--db-server" | "--server" => Some("<DB_SERVER>"),
        "--db-name" | "--database" => Some("<DB_NAME>"),
        "--db-user" | "--user" => Some("<DB_USER>"),
        "--db-path" | "--config" | "--rows-dir" => Some("<PATH>"),
        _ => None,
    }
}

fn looks_like_filesystem_path(arg: &str) -> bool {
    if arg.starts_with("http://") || arg.starts_with("https://") {
        return false;
    }
    let bytes = arg.as_bytes();
    let win_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    let unc = arg.starts_with("\\\\");
    let unix_abs = arg.starts_with('/') && arg.len() > 1;
    let has_sep_and_not_flag =
        !arg.starts_with('-') && (arg.contains('\\') || arg.contains('/')) && arg.len() > 3;
    win_drive || unc || unix_abs || has_sep_and_not_flag
}

fn redact_path(raw: &str) -> String {
    let trimmed = raw.trim_end_matches(['\\', '/']);
    let base = trimmed
        .rsplit(['\\', '/'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    if let Some((_, ext)) = base.rsplit_once('.')
        && matches!(
            ext.to_ascii_lowercase().as_str(),
            "cf" | "cfe" | "epf" | "erf" | "xml" | "mdo" | "json" | "toml" | "yml" | "yaml" | "1cd"
        )
    {
        if base.eq_ignore_ascii_case("Configuration.xml")
            || base.eq_ignore_ascii_case("Configuration.mdo")
            || base.eq_ignore_ascii_case("ConfigDumpInfo.xml")
            || base.eq_ignore_ascii_case("Form.xml")
        {
            return format!("<PATH>/{base}");
        }
        return format!("<PATH>/*.{ext}");
    }
    "<PATH>".to_owned()
}

/// Produces a sanitized argv vector safe for public GitHub Issues.
pub fn sanitize_argv(raw_args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(raw_args.len());
    let mut next_placeholder: Option<&'static str> = None;
    for (idx, arg) in raw_args.iter().enumerate() {
        if idx == 0 {
            out.push("ibcmd-rs".to_owned());
            continue;
        }
        if let Some(placeholder) = next_placeholder.take() {
            out.push(placeholder.to_owned());
            continue;
        }
        if is_secret_flag(arg) {
            out.push(arg.clone());
            next_placeholder = Some("<REDACTED>");
            continue;
        }
        if let Some(placeholder) = named_redaction_flag(arg) {
            out.push(arg.clone());
            next_placeholder = Some(placeholder);
            continue;
        }
        if let Some((flag, value)) = arg.split_once('=')
            && flag.starts_with('-')
        {
            if is_secret_flag(flag) {
                out.push(format!("{flag}=<REDACTED>"));
                continue;
            }
            if let Some(placeholder) = named_redaction_flag(flag) {
                out.push(format!("{flag}={placeholder}"));
                continue;
            }
            if looks_like_filesystem_path(value) {
                out.push(format!("{flag}={}", redact_path(value)));
                continue;
            }
            out.push(scrub_secrets(arg));
            continue;
        }
        if looks_like_filesystem_path(arg) {
            out.push(redact_path(arg));
        } else {
            out.push(scrub_secrets(arg));
        }
    }
    out
}

/// Derives a concise subcommand label (e.g. `infobase config export`, `cf bootstrap`).
pub fn infer_command_label(raw_args: &[String]) -> String {
    let words: Vec<&str> = raw_args
        .iter()
        .skip(1)
        .take_while(|a| !a.starts_with('-') && !looks_like_filesystem_path(a))
        .take(3)
        .map(String::as_str)
        .collect();
    if words.is_empty() {
        "ibcmd-rs".to_owned()
    } else {
        words.join(" ")
    }
}

fn find_flag_value(raw_args: &[String], names: &[&str]) -> Option<String> {
    let mut iter = raw_args.iter().skip(1);
    while let Some(arg) = iter.next() {
        for &name in names {
            if arg.eq_ignore_ascii_case(name) {
                return iter.next().cloned();
            }
            if let Some((flag, value)) = arg.split_once('=')
                && flag.eq_ignore_ascii_case(name)
            {
                return Some(value.to_owned());
            }
        }
    }
    None
}

fn extract_xml_tag_value(text: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    let value = text[start..end].trim();
    (!value.is_empty() && value.len() <= 64).then(|| value.to_owned())
}

fn probe_source_tree_metadata(raw_args: &[String]) -> (Option<String>, Option<String>) {
    for arg in raw_args.iter().skip(1) {
        let candidate = arg
            .split_once('=')
            .map(|(_, v)| v)
            .unwrap_or(arg.as_str())
            .trim();
        if candidate.is_empty() || candidate.starts_with('-') {
            continue;
        }
        let path = Path::new(candidate);
        let cfg_xml = if path.is_dir() {
            let designer = path.join("Configuration.xml");
            if designer.is_file() {
                Some(designer)
            } else {
                let edt = path
                    .join("src")
                    .join("Configuration")
                    .join("Configuration.mdo");
                edt.is_file().then_some(edt)
            }
        } else if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
            n.eq_ignore_ascii_case("Configuration.xml")
                || n.eq_ignore_ascii_case("Configuration.mdo")
        }) && path.is_file()
        {
            Some(path.to_path_buf())
        } else {
            None
        };
        let Some(cfg_path) = cfg_xml else {
            continue;
        };
        let Ok(mut file) = fs::File::open(&cfg_path) else {
            continue;
        };
        let mut buf = vec![0u8; MAX_CONFIG_PROBE_BYTES];
        let Ok(read) = file.read(&mut buf) else {
            continue;
        };
        let text = String::from_utf8_lossy(&buf[..read]);
        let compat = extract_xml_tag_value(&text, "CompatibilityMode")
            .or_else(|| extract_xml_tag_value(&text, "ConfigurationExtensionCompatibilityMode"))
            .or_else(|| extract_xml_tag_value(&text, "compatibilityMode"))
            .or_else(|| extract_xml_tag_value(&text, "configurationExtensionCompatibilityMode"));
        let purpose = extract_xml_tag_value(&text, "ConfigurationExtensionPurpose")
            .or_else(|| extract_xml_tag_value(&text, "configurationExtensionPurpose"));
        if compat.is_some() || purpose.is_some() {
            return (compat, purpose);
        }
    }
    (None, None)
}

fn infer_target_kind(error_text: &str) -> Option<String> {
    const KINDS: &[&str] = &[
        "AccumulationRegister",
        "AccountingRegister",
        "BusinessProcess",
        "CalculationRegister",
        "ChartOfAccounts",
        "ChartOfCalculationTypes",
        "ChartOfCharacteristicTypes",
        "CommonAttribute",
        "CommonCommand",
        "CommonForm",
        "CommonModule",
        "CommonPicture",
        "CommonTemplate",
        "Configuration",
        "Constant",
        "DataProcessor",
        "DefinedType",
        "Document",
        "DocumentJournal",
        "DocumentNumerator",
        "Enum",
        "EventSubscription",
        "ExchangePlan",
        "ExternalDataSource",
        "FilterCriterion",
        "FunctionalOption",
        "FunctionalOptionsParameter",
        "HTTPService",
        "InformationRegister",
        "Language",
        "Report",
        "Role",
        "ScheduledJob",
        "Sequence",
        "SessionParameter",
        "SettingsStorage",
        "StyleItem",
        "Subsystem",
        "Task",
        "WebService",
        "WSReference",
        "XDTOPackage",
        "Catalog",
    ];
    KINDS
        .iter()
        .find(|&&kind| error_text.contains(kind))
        .map(|&kind| kind.to_owned())
}

/// Extracts non-sensitive 1C technical context from raw argv, env, and source tree.
pub fn extract_context(raw_args: &[String], error_text: &str) -> ReportContext {
    let dbms = find_flag_value(raw_args, &["--dbms"])
        .or_else(|| find_flag_value(raw_args, &["--db-path"]).map(|_| "File".to_owned()));
    let platform = find_flag_value(raw_args, &["--platform"]).or_else(|| {
        std::env::var(crate::settings::ENV_PLATFORM)
            .ok()
            .filter(|v| !v.trim().is_empty())
    });
    let source_format = find_flag_value(raw_args, &["--source-format"]);
    let source_profile = find_flag_value(raw_args, &["--source-profile", "--source-version"]);
    let (compatibility_mode, extension_purpose) = probe_source_tree_metadata(raw_args);
    let target_kind = infer_target_kind(error_text);

    ReportContext {
        dbms,
        platform,
        source_format,
        source_profile,
        compatibility_mode,
        extension_purpose,
        target_kind,
    }
}

/// Computes a stable 16-hex fingerprint for client/server deduplication.
pub fn compute_fingerprint(command: &str, error_summary: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(command.trim().to_ascii_lowercase().as_bytes());
    hasher.update(b"|");
    hasher.update(error_summary.trim().as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(16);
    for byte in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn truncate_utf8(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    &input[..end]
}

fn summarize_error(details: &str) -> String {
    let scrubbed = scrub_secrets(details);
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&scrubbed)
        && let Some(first_err) = json
            .get("errors")
            .and_then(serde_json::Value::as_array)
            .and_then(|arr| arr.first())
    {
        let code = first_err
            .get("code")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let msg = first_err
            .get("message")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let combined = match (code.is_empty(), msg.is_empty()) {
            (false, false) => format!("{code}: {msg}"),
            (true, false) => msg.to_owned(),
            (false, true) => code.to_owned(),
            (true, true) => String::new(),
        };
        if !combined.is_empty() {
            return if combined.len() > 240 {
                format!("{}...", truncate_utf8(&combined, 240))
            } else {
                combined
            };
        }
    }
    let first = scrubbed
        .lines()
        .map(str::trim)
        .find(|line| {
            !line.is_empty()
                && *line != "{"
                && *line != "}"
                && !line.starts_with("\"schema_version\"")
                && !line.starts_with("\"command\"")
                && !line.starts_with("\"ok\"")
        })
        .unwrap_or("command failed");
    if first.len() > 240 {
        format!("{}...", truncate_utf8(first, 240))
    } else {
        first.to_owned()
    }
}

/// Builds a sanitized [`ErrorReport`] ready for local Markdown export and HTTPS intake.
pub fn build_report(
    raw_args: &[String],
    command_override: Option<&str>,
    exit_code: i32,
    panic: bool,
    error_details: &str,
) -> ErrorReport {
    let command = command_override
        .map(str::to_owned)
        .unwrap_or_else(|| infer_command_label(raw_args));
    let sanitized_details = scrub_secrets(error_details);
    let error_summary = summarize_error(&sanitized_details);
    let context = extract_context(raw_args, &sanitized_details);
    let argv = sanitize_argv(raw_args);
    let fingerprint = compute_fingerprint(&command, &error_summary);

    ErrorReport {
        schema_version: 1,
        tool: "ibcmd-rs".to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        command,
        argv,
        exit_code,
        panic,
        error_summary,
        error_details: sanitized_details,
        context,
        fingerprint,
    }
}

/// Formats an [`ErrorReport`] as clean GitHub-ready Markdown.
pub fn render_markdown(report: &ErrorReport) -> String {
    let mut out = String::new();
    out.push_str("# ibcmd-rs Diagnostic Report\n\n");
    out.push_str("## Environment\n\n");
    out.push_str("| Field | Value |\n|---|---|\n");
    out.push_str(&format!("| `ibcmd-rs` version | `{}` |\n", report.version));
    out.push_str(&format!(
        "| OS / Arch | `{}` / `{}` |\n",
        report.os, report.arch
    ));
    out.push_str(&format!("| Command | `{}` |\n", report.command));
    out.push_str(&format!(
        "| Exit code / Panic | `{}` / `{}` |\n",
        report.exit_code, report.panic
    ));
    out.push_str(&format!("| Fingerprint | `{}` |\n", report.fingerprint));

    let ctx_fields = [
        ("DBMS", report.context.dbms.as_deref()),
        ("Platform / Storage", report.context.platform.as_deref()),
        ("Source format", report.context.source_format.as_deref()),
        ("Source profile", report.context.source_profile.as_deref()),
        (
            "CompatibilityMode",
            report.context.compatibility_mode.as_deref(),
        ),
        (
            "Extension purpose",
            report.context.extension_purpose.as_deref(),
        ),
        ("Target object", report.context.target_kind.as_deref()),
    ];
    if ctx_fields.iter().any(|(_, v)| v.is_some()) {
        out.push_str("\n## 1C Context\n\n| Field | Value |\n|---|---|\n");
        for (label, value) in ctx_fields {
            if let Some(value) = value {
                out.push_str(&format!("| {label} | `{value}` |\n"));
            }
        }
    }

    if !report.argv.is_empty() {
        out.push_str("\n## Sanitized Command Line\n\n```text\n");
        out.push_str(&report.argv.join(" "));
        out.push_str("\n```\n");
    }

    out.push_str("\n## Error Summary\n\n```text\n");
    out.push_str(&report.error_summary);
    out.push_str("\n```\n");

    if !report.error_details.is_empty() {
        out.push_str("\n## Full Error Details\n\n```text\n");
        out.push_str(&report.error_details);
        out.push_str("\n```\n");
    }
    out
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

/// Builds a pre-filled GitHub Issue URL as an offline-safe fallback.
pub fn build_prefilled_issue_url(report: &ErrorReport) -> String {
    let title = format!("[auto-report] {}: {}", report.command, report.error_summary);
    let title = truncate_utf8(&title, 120);
    let rendered = render_markdown(report);
    let body = if rendered.len() > 3500 {
        format!(
            "{}\n... (attach the saved local .md report for full details)\n",
            truncate_utf8(&rendered, 3500)
        )
    } else {
        rendered
    };
    format!(
        "{GITHUB_NEW_ISSUE_URL}?labels=bug,auto-report&title={}&body={}",
        percent_encode(title),
        percent_encode(&body)
    )
}

/// Saves the Markdown diagnostic report to `dir` and returns its path.
pub fn write_local_report(report: &ErrorReport, dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dir)
        .with_context(|| format!("create report directory `{}`", dir.display()))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let filename = format!("ibcmd-rs-report-{stamp}-{}.md", &report.fingerprint[..8]);
    let path = dir.join(filename);
    fs::write(&path, render_markdown(report))
        .with_context(|| format!("write diagnostic report `{}`", path.display()))?;
    Ok(path)
}

struct ParsedUrl<'a> {
    https: bool,
    host: &'a str,
    port: u16,
    path: &'a str,
}

fn parse_http_url(url: &str) -> Result<ParsedUrl<'_>> {
    let (https, rest, default_port) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest, 443u16)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest, 80u16)
    } else {
        bail!("unsupported report endpoint scheme (expected https:// or http://): {url}");
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
            (h, p.parse::<u16>().context("invalid endpoint port")?)
        }
        _ => (authority, default_port),
    };
    if host.is_empty() {
        bail!("report endpoint URL has an empty host");
    }
    Ok(ParsedUrl {
        https,
        host,
        port,
        path,
    })
}

fn send_http_request<S: Read + Write>(
    stream: &mut S,
    host_header: &str,
    path: &str,
    body: &[u8],
) -> Result<(u16, Vec<u8>)> {
    let req = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         User-Agent: ibcmd-rs/{}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n",
        env!("CARGO_PKG_VERSION"),
        body.len()
    );
    stream.write_all(req.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;

    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut expected_total: Option<usize> = None;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len() + n > MAX_HTTP_RESPONSE_BYTES {
                    bail!("report endpoint response exceeded {MAX_HTTP_RESPONSE_BYTES} bytes");
                }
                raw.extend_from_slice(&chunk[..n]);
                if expected_total.is_none()
                    && let Some(split) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                    && let Ok(header_text) = std::str::from_utf8(&raw[..split])
                    && let Some(cl) = header_text.lines().skip(1).find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.trim()
                            .eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                {
                    expected_total = Some(split + 4 + cl);
                }
                if let Some(total) = expected_total
                    && raw.len() >= total
                {
                    break;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
                ) && !raw.is_empty() =>
            {
                break;
            }
            Err(err) => return Err(err.into()),
        }
    }

    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .context("malformed HTTP response from report endpoint")?;
    let header_text = std::str::from_utf8(&raw[..split]).context("non-UTF-8 HTTP headers")?;
    let mut header_lines = header_text.lines();
    let status_line = header_lines.next().context("missing HTTP status line")?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .with_context(|| format!("invalid HTTP status line: {status_line}"))?;

    let mut headers = BTreeMap::<String, String>::new();
    for line in header_lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    let body_bytes = &raw[split + 4..];
    let decoded = if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        decode_chunked_body(body_bytes)?
    } else {
        body_bytes.to_vec()
    };
    Ok((status, decoded))
}

fn decode_chunked_body(mut input: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(crlf) = input.windows(2).position(|w| w == b"\r\n") {
        let size_hex = std::str::from_utf8(&input[..crlf])?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_hex, 16)
            .with_context(|| format!("invalid chunked size `{size_hex}`"))?;
        input = &input[crlf + 2..];
        if size == 0 {
            break;
        }
        if input.len() < size {
            bail!("truncated chunked HTTP response");
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size..];
        if let Some(rest) = input.strip_prefix(b"\r\n") {
            input = rest;
        }
    }
    Ok(out)
}

/// Submits a sanitized [`ErrorReport`] via HTTP/HTTPS POST to `endpoint`.
pub fn post_report(endpoint: &str, report: &ErrorReport) -> Result<SubmitResponse> {
    let parsed = parse_http_url(endpoint)?;
    let addr = (parsed.host, parsed.port)
        .to_socket_addrs()
        .with_context(|| format!("resolve report endpoint `{}`", parsed.host))?
        .next()
        .ok_or_else(|| anyhow!("no addresses resolved for `{}`", parsed.host))?;

    let tcp = TcpStream::connect_timeout(&addr, HTTP_TIMEOUT)
        .with_context(|| format!("connect to report endpoint `{endpoint}`"))?;
    tcp.set_read_timeout(Some(HTTP_TIMEOUT))?;
    tcp.set_write_timeout(Some(HTTP_TIMEOUT))?;

    let payload = serde_json::to_vec(report)?;
    let host_header =
        if (parsed.https && parsed.port == 443) || (!parsed.https && parsed.port == 80) {
            parsed.host.to_owned()
        } else {
            format!("{}:{}", parsed.host, parsed.port)
        };

    let (status, resp_body) = if parsed.https {
        let mut roots = rustls::RootCertStore::empty();
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        if roots.is_empty() {
            bail!("no trusted system TLS root certificates available");
        }
        let config = rustls::ClientConfig::builder_with_provider(
            rustls::crypto::aws_lc_rs::default_provider().into(),
        )
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::try_from(parsed.host.to_owned())
            .map_err(|_| anyhow!("invalid TLS server name `{}`", parsed.host))?;
        let conn = rustls::ClientConnection::new(Arc::new(config), server_name)?;
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        send_http_request(&mut tls, &host_header, parsed.path, &payload)?
    } else {
        let mut tcp = tcp;
        send_http_request(&mut tcp, &host_header, parsed.path, &payload)?
    };

    if !(200..300).contains(&status) {
        let snippet = String::from_utf8_lossy(&resp_body);
        bail!("report endpoint returned HTTP {status}: {snippet}");
    }
    let response: SubmitResponse =
        serde_json::from_slice(&resp_body).context("decode report endpoint JSON response")?;
    if !response.ok {
        bail!("report endpoint rejected submission");
    }
    Ok(response)
}

/// Handles a command failure when opt-in reporting is enabled: writes the local
/// Markdown report and submits it to the intake endpoint (or prints a fallback URL).
pub fn handle_failure(
    config: &ReportConfig,
    raw_args: &[String],
    command_override: Option<&str>,
    exit_code: i32,
    panic: bool,
    error_details: &str,
) {
    if !config.enabled {
        return;
    }

    let report = build_report(raw_args, command_override, exit_code, panic, error_details);
    match write_local_report(&report, &config.report_dir) {
        Ok(path) => eprintln!("[REPORT] Saved diagnostic report: {}", path.display()),
        Err(err) => eprintln!("[REPORT] Could not write local report: {err:#}"),
    }

    let endpoint = config.endpoint.trim();
    if endpoint.is_empty()
        || endpoint.eq_ignore_ascii_case("off")
        || endpoint.eq_ignore_ascii_case("local")
        || endpoint.eq_ignore_ascii_case("none")
    {
        eprintln!(
            "[REPORT] Open pre-filled GitHub issue: {}",
            build_prefilled_issue_url(&report)
        );
        return;
    }

    match post_report(endpoint, &report) {
        Ok(resp) => {
            if resp.deduplicated {
                eprintln!(
                    "[REPORT] Added occurrence to existing GitHub issue #{}: {}",
                    resp.issue_number, resp.issue_url
                );
            } else {
                eprintln!(
                    "[REPORT] Created GitHub issue #{}: {}",
                    resp.issue_number, resp.issue_url
                );
            }
        }
        Err(err) => {
            eprintln!("[REPORT] Could not submit report to `{endpoint}`: {err:#}");
            eprintln!(
                "[REPORT] Open pre-filled GitHub issue manually: {}",
                build_prefilled_issue_url(&report)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn strip_global_report_args_extracts_flags_before_and_after_subcommand_only_before_dashdash() {
        let raw = vec![
            OsString::from("ibcmd-rs"),
            OsString::from("infobase"),
            OsString::from("config"),
            OsString::from("export"),
            OsString::from("--report-issue"),
            OsString::from("--report-endpoint=http://127.0.0.1:9999/v1/report"),
            OsString::from("--report-dir"),
            OsString::from("/tmp/reports"),
            OsString::from("--"),
            OsString::from("--report-issue"),
        ];
        let (remaining, flags) = strip_global_report_args(raw);
        assert!(flags.enabled);
        assert_eq!(
            flags.endpoint.as_deref(),
            Some("http://127.0.0.1:9999/v1/report")
        );
        assert_eq!(flags.report_dir, Some(PathBuf::from("/tmp/reports")));
        assert_eq!(
            remaining,
            vec![
                OsString::from("ibcmd-rs"),
                OsString::from("infobase"),
                OsString::from("config"),
                OsString::from("export"),
                OsString::from("--"),
                OsString::from("--report-issue"),
            ]
        );
    }

    #[test]
    fn sanitize_argv_and_scrub_secrets_redact_credentials_servers_and_paths() {
        let raw = vec![
            "C:\\Tools\\ibcmd-rs.exe".to_owned(),
            "infobase".to_owned(),
            "config".to_owned(),
            "export".to_owned(),
            "--db-server".to_owned(),
            "sql-internal.corp.local".to_owned(),
            "--db-name=secret_erp_db".to_owned(),
            "--db-user".to_owned(),
            "sa".to_owned(),
            "--db-pwd".to_owned(),
            "SuperSecret123!".to_owned(),
            "--token=github_pat_1234567890abcdef1234567890".to_owned(),
            "C:\\Users\\Operator\\Projects\\MyExt\\out.cfe".to_owned(),
            "/home/operator/work/Configuration.xml".to_owned(),
        ];
        let sanitized = sanitize_argv(&raw);
        assert_eq!(sanitized[0], "ibcmd-rs");
        assert!(sanitized.contains(&"<DB_SERVER>".to_owned()));
        assert!(sanitized.contains(&"--db-name=<DB_NAME>".to_owned()));
        assert!(sanitized.contains(&"<DB_USER>".to_owned()));
        assert!(sanitized.contains(&"<REDACTED>".to_owned()));
        assert!(sanitized.contains(&"--token=<REDACTED>".to_owned()));
        assert!(sanitized.contains(&"<PATH>/*.cfe".to_owned()));
        assert!(sanitized.contains(&"<PATH>/Configuration.xml".to_owned()));
        let joined = sanitized.join(" ");
        assert!(!joined.contains("SuperSecret123!"));
        assert!(!joined.contains("sql-internal.corp.local"));
        assert!(!joined.contains("secret_erp_db"));
        assert!(!joined.contains("Operator"));
        assert!(!joined.contains("github_pat_"));

        let scrubbed = scrub_secrets(
            "failed auth Bearer eyJhbGciOiJIUzI1NiJ9.payload with password=topsecret and github_pat_1234567890abcdef1234",
        );
        assert!(!scrubbed.contains("eyJhbGciOi"));
        assert!(!scrubbed.contains("topsecret"));
        assert!(!scrubbed.contains("github_pat_"));
    }

    #[test]
    fn extract_context_reads_flags_and_configuration_xml_enums() {
        let dir = std::env::temp_dir().join(format!(
            "ibcmd-report-ctx-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("Configuration.xml"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MetaDataObject version="2.20">
  <Configuration uuid="11111111-1111-4111-8111-111111111111">
    <Properties>
      <Name>SecretNameNeverReported</Name>
      <ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>
      <ConfigurationExtensionPurpose>Customization</ConfigurationExtensionPurpose>
    </Properties>
  </Configuration>
</MetaDataObject>"#,
        )
        .unwrap();

        let args = vec![
            "ibcmd-rs".to_owned(),
            "cf".to_owned(),
            "bootstrap".to_owned(),
            dir.display().to_string(),
            "--platform".to_owned(),
            "8.3.27.2214".to_owned(),
            "--source-version=2.20".to_owned(),
        ];
        let ctx = extract_context(&args, "Catalog descriptor missing field");
        assert_eq!(ctx.platform.as_deref(), Some("8.3.27.2214"));
        assert_eq!(ctx.source_profile.as_deref(), Some("2.20"));
        assert_eq!(ctx.compatibility_mode.as_deref(), Some("Version8_3_27"));
        assert_eq!(ctx.extension_purpose.as_deref(), Some("Customization"));
        assert_eq!(ctx.target_kind.as_deref(), Some("Catalog"));

        let report = build_report(&args, None, 2, false, "Catalog descriptor missing field");
        let md = render_markdown(&report);
        assert!(!md.contains("SecretNameNeverReported"));
        assert!(md.contains("Version8_3_27"));
        assert!(md.contains("Customization"));

        let url = build_prefilled_issue_url(&report);
        assert!(url.starts_with(GITHUB_NEW_ISSUE_URL));
        assert!(url.contains("labels=bug,auto-report"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn post_report_submits_json_over_http_loopback_and_parses_issue_response() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_bytes = Vec::new();
            let mut buf = [0u8; 4096];
            loop {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                req_bytes.extend_from_slice(&buf[..n]);
                if let Some(split) = req_bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    let hdr = std::str::from_utf8(&req_bytes[..split]).unwrap();
                    let cl: usize = hdr
                        .lines()
                        .skip(1)
                        .find_map(|line| {
                            let (k, v) = line.split_once(':')?;
                            k.trim()
                                .eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if req_bytes.len() >= split + 4 + cl {
                        break;
                    }
                }
            }
            let req = String::from_utf8_lossy(&req_bytes).into_owned();
            assert!(req.starts_with("POST /v1/report HTTP/1.1\r\n"), "{req}");
            let body_json = r#"{"ok":true,"issue_number":42,"issue_url":"https://github.com/Untru/ibcmd-rs/issues/42","deduplicated":false}"#;
            let resp = format!(
                "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body_json.len(),
                body_json
            );
            stream.write_all(resp.as_bytes()).unwrap();
            let _ = stream.flush();
            let _ = stream.shutdown(std::net::Shutdown::Write);
            req
        });

        let report = build_report(
            &[
                "ibcmd-rs".to_owned(),
                "cf".to_owned(),
                "export".to_owned(),
                "--platform".to_owned(),
                "8.3.27.2214".to_owned(),
            ],
            None,
            2,
            false,
            "simulated failure on InformationRegister",
        );
        let endpoint = format!("http://{addr}/v1/report");
        let resp = post_report(&endpoint, &report).unwrap();
        assert_eq!(resp.issue_number, 42);
        assert_eq!(
            resp.issue_url,
            "https://github.com/Untru/ibcmd-rs/issues/42"
        );
        assert!(!resp.deduplicated);

        let received = server.join().unwrap();
        assert!(received.contains("\"schema_version\":1"));
        assert!(received.contains("\"tool\":\"ibcmd-rs\""));
        assert!(received.contains("\"target_kind\":\"InformationRegister\""));
    }

    #[test]
    fn cyrillic_utf8_errors_and_json_reports_do_not_panic_and_extract_clean_summary() {
        let json_err = r#"{
  "schema_version": 1,
  "command": "export",
  "ok": false,
  "errors": [
    {
      "code": "open_failed",
      "message": "failed to read file: Системе не удается найти указанный путь. (os error 3) password=секрет"
    }
  ]
}"#;
        let report = build_report(
            &["ibcmd-rs".to_owned(), "cf".to_owned(), "export".to_owned()],
            None,
            2,
            false,
            json_err,
        );
        assert!(
            report
                .error_summary
                .starts_with("open_failed: failed to read file:")
        );
        assert!(!report.error_summary.contains("секрет"));
        assert!(!report.error_details.contains("секрет"));
        let url = build_prefilled_issue_url(&report);
        assert!(url.starts_with(GITHUB_NEW_ISSUE_URL));
    }

    #[test]
    fn scrub_secrets_redacts_os_user_home_paths_including_json_escaped_windows_paths() {
        let input = r#"{"input":"C:\\Users\\alice\\work\\cfg","alt":"D:\Users\bob\proj","mac":"/Users/carol/repo","lin":"/home/dave/src"}"#;
        let scrubbed = scrub_secrets(input);
        assert!(!scrubbed.contains("alice"), "{scrubbed}");
        assert!(!scrubbed.contains("bob"), "{scrubbed}");
        assert!(!scrubbed.contains("carol"), "{scrubbed}");
        assert!(!scrubbed.contains("dave"), "{scrubbed}");
        assert!(scrubbed.contains(r#"<USER_HOME>\\work\\cfg"#), "{scrubbed}");
        assert!(scrubbed.contains(r#"<USER_HOME>\proj"#), "{scrubbed}");
        assert!(scrubbed.contains("<USER_HOME>/repo"), "{scrubbed}");
        assert!(scrubbed.contains("<USER_HOME>/src"), "{scrubbed}");
    }
}
