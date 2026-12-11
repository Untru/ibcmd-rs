//! Private repro-bundle packaging and streaming upload (`ibcmd-rs report-upload`
//! and interactive post-failure prompt).
//!
//! Uploaded files go exclusively to the maintainer's private intake server and
//! are never published to GitHub Issues.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, IsTerminal, Read, Seek, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail, ensure};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use serde::Deserialize;

use crate::error_report::{ReportConfig, percent_encode};

pub const MAX_UPLOAD_BYTES: u64 = 500 * 1024 * 1024;
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_HTTP_RESPONSE_BYTES: usize = 64 * 1024;
const MAX_ERROR_FILES: usize = 200;

const LOCAL_FILE_HEADER_SIG: u32 = 0x0403_4b50;
const CENTRAL_DIR_HEADER_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;
const ZIP_VERSION_NEEDED: u16 = 20;
const ZIP_VERSION_MADE_BY: u16 = 20;
const ZIP_FLAG_UTF8: u16 = 0x0800;
const ZIP_METHOD_STORED: u16 = 0;
const ZIP_METHOD_DEFLATE: u16 = 8;

/// Response returned by `POST /v1/upload/<token>`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct UploadResponse {
    pub ok: bool,
    pub upload_id: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub issue_number: Option<u64>,
}

/// Auto-detected files/directories that can reproduce a failed command.
#[derive(Clone, Debug, Default)]
pub struct ReproCandidates {
    pub source_root: Option<PathBuf>,
    pub source_bytes: u64,
    pub error_files: Vec<PathBuf>,
    pub error_files_bytes: u64,
}

/// Temporary file automatically deleted on drop.
struct TempUploadFile {
    path: PathBuf,
    cleanup: bool,
}

impl Drop for TempUploadFile {
    fn drop(&mut self) {
        if self.cleanup {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Detects the source project/container and any specific files referenced by an error.
pub fn detect_candidates(raw_args: &[String], error_details: &str) -> ReproCandidates {
    let mut source_root: Option<PathBuf> = None;

    // 1. Prefer an existing 1C XML/EDT directory or .cf/.cfe/.epf/.erf container in argv.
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
        if path.is_dir() {
            if path.join("Configuration.xml").is_file()
                || path
                    .join("src")
                    .join("Configuration")
                    .join("Configuration.mdo")
                    .is_file()
            {
                source_root = Some(path.to_path_buf());
                break;
            }
            if source_root.is_none() {
                source_root = Some(path.to_path_buf());
            }
        } else if path.is_file()
            && let Some(ext) = path.extension().and_then(|e| e.to_str())
            && matches!(
                ext.to_ascii_lowercase().as_str(),
                "cf" | "cfe" | "epf" | "erf" | "zip"
            )
        {
            source_root = Some(path.to_path_buf());
            break;
        }
    }

    // 2. Scan error text for relative/absolute file paths that exist on disk.
    let mut found_files = BTreeSet::<PathBuf>::new();
    let root_dir = source_root.as_deref().filter(|p| p.is_dir());

    for token in tokenize_path_candidates(error_details) {
        if found_files.len() >= MAX_ERROR_FILES {
            break;
        }
        let normalized = token.replace('\\', "/");
        if normalized.contains("..") {
            continue;
        }
        let direct = PathBuf::from(&token);
        if direct.is_file() {
            found_files.insert(direct);
            continue;
        }
        if let Some(root) = root_dir {
            let rel = normalized.trim_start_matches("./").trim_start_matches('/');
            if !rel.is_empty() {
                let joined = root.join(rel);
                if joined.is_file() {
                    found_files.insert(joined);
                }
            }
        }
    }

    // Always include Configuration.xml / Configuration.mdo alongside targeted error files.
    if !found_files.is_empty()
        && let Some(root) = root_dir
    {
        for meta_rel in [
            "Configuration.xml",
            "ConfigDumpInfo.xml",
            "src/Configuration/Configuration.mdo",
        ] {
            let p = root.join(meta_rel);
            if p.is_file() {
                found_files.insert(p);
            }
        }
    }

    let error_files: Vec<PathBuf> = found_files.into_iter().collect();
    let error_files_bytes: u64 = error_files
        .iter()
        .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
        .sum();
    let source_bytes = source_root
        .as_deref()
        .map(|p| estimate_path_bytes(p, MAX_UPLOAD_BYTES * 2))
        .unwrap_or(0);

    ReproCandidates {
        source_root,
        source_bytes,
        error_files,
        error_files_bytes,
    }
}

fn tokenize_path_candidates(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}'
            )
    }) {
        let trimmed = part.trim_end_matches(':');
        if trimmed.len() < 4 {
            continue;
        }
        let has_sep = trimmed.contains('/') || trimmed.contains('\\');
        let has_known_ext = trimmed.rsplit_once('.').is_some_and(|(_, ext)| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "xml"
                    | "mdo"
                    | "bsl"
                    | "form"
                    | "dcss"
                    | "mxlx"
                    | "html"
                    | "txt"
                    | "rights"
                    | "cf"
                    | "cfe"
                    | "epf"
                    | "erf"
            )
        });
        if has_known_ext && (has_sep || trimmed.eq_ignore_ascii_case("Configuration.xml")) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

fn estimate_path_bytes(path: &Path, cap: u64) -> u64 {
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    for entry in walkdir::WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !should_skip_dir_entry(e.path()))
        .flatten()
    {
        if entry.file_type().is_file() {
            total = total.saturating_add(entry.metadata().map(|m| m.len()).unwrap_or(0));
            if total >= cap {
                return cap;
            }
        }
    }
    total
}

fn should_skip_dir_entry(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    matches!(
        name,
        ".git" | "target" | "node_modules" | ".metadata" | ".idea" | ".vscode"
    )
}

fn format_human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} Б")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} КБ", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} МБ", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn is_direct_upload_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "cf" | "cfe"
                        | "epf"
                        | "erf"
                        | "zip"
                        | "7z"
                        | "gz"
                        | "tar"
                        | "xml"
                        | "mdo"
                        | "bsl"
                        | "json"
                        | "txt"
                        | "log"
                )
            })
}

/// Packs one or more paths into a streaming temporary ZIP file on disk (enforcing `max_bytes`).
pub fn pack_paths_to_zip(
    paths: &[PathBuf],
    base_root: Option<&Path>,
    dest_zip: &Path,
    max_bytes: u64,
) -> Result<(usize, u64)> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_names = BTreeSet::<String>::new();

    for input in paths {
        ensure!(input.exists(), "path does not exist: {}", input.display());
        if input.is_file() {
            let rel = base_root
                .and_then(|root| input.strip_prefix(root).ok())
                .map(path_to_zip_name)
                .unwrap_or_else(|| {
                    input
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "file.bin".to_owned())
                });
            if seen_names.insert(rel.clone()) {
                files.push((rel, input.clone()));
            }
        } else if input.is_dir() {
            let dir_prefix = input
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty() && s != "." && s != "..");
            for entry in walkdir::WalkDir::new(input)
                .follow_links(false)
                .into_iter()
                .filter_entry(|e| e.depth() == 0 || !should_skip_dir_entry(e.path()))
            {
                let entry = entry?;
                if !entry.file_type().is_file() {
                    continue;
                }
                let rel_path = entry
                    .path()
                    .strip_prefix(input)
                    .unwrap_or_else(|_| entry.path());
                let rel_str = path_to_zip_name(rel_path);
                let zip_name = if paths.len() > 1 {
                    match &dir_prefix {
                        Some(prefix) => format!("{prefix}/{rel_str}"),
                        None => rel_str,
                    }
                } else {
                    rel_str
                };
                if seen_names.insert(zip_name.clone()) {
                    files.push((zip_name, entry.path().to_path_buf()));
                }
            }
        }
    }

    ensure!(!files.is_empty(), "no files found to package for upload");
    ensure!(
        files.len() <= u16::MAX as usize,
        "too many files ({}) for standard ZIP archive (max {})",
        files.len(),
        u16::MAX
    );

    let file = File::create(dest_zip)
        .with_context(|| format!("create temporary archive `{}`", dest_zip.display()))?;
    let mut writer = BufWriter::new(file);
    let mut central = Vec::<u8>::new();
    let mut written: u64 = 0;

    for (name, full_path) in &files {
        let name_bytes = name.as_bytes();
        ensure!(
            name_bytes.len() <= u16::MAX as usize,
            "archive entry path too long: {name}"
        );
        let local_offset =
            u32::try_from(written).context("archive exceeded 4 GiB ZIP32 offset limit")?;

        let raw = fs::read(full_path).with_context(|| format!("read `{}`", full_path.display()))?;
        let raw_len = u32::try_from(raw.len())
            .with_context(|| format!("file too large for ZIP32: {name}"))?;
        let mut crc = Crc::new();
        crc.update(&raw);
        let crc32 = crc.sum();

        let (method, data) = if raw.is_empty() {
            (ZIP_METHOD_STORED, Vec::new())
        } else {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::fast());
            enc.write_all(&raw)?;
            let deflated = enc.finish()?;
            if deflated.len() < raw.len() {
                (ZIP_METHOD_DEFLATE, deflated)
            } else {
                (ZIP_METHOD_STORED, raw)
            }
        };
        let comp_len = u32::try_from(data.len())
            .with_context(|| format!("compressed file too large: {name}"))?;
        let name_len = name_bytes.len() as u16;

        let mut hdr = Vec::with_capacity(30 + name_bytes.len());
        push_u32(&mut hdr, LOCAL_FILE_HEADER_SIG);
        push_u16(&mut hdr, ZIP_VERSION_NEEDED);
        push_u16(&mut hdr, ZIP_FLAG_UTF8);
        push_u16(&mut hdr, method);
        push_u16(&mut hdr, 0);
        push_u16(&mut hdr, 0);
        push_u32(&mut hdr, crc32);
        push_u32(&mut hdr, comp_len);
        push_u32(&mut hdr, raw_len);
        push_u16(&mut hdr, name_len);
        push_u16(&mut hdr, 0);
        hdr.extend_from_slice(name_bytes);

        written = written
            .saturating_add(hdr.len() as u64)
            .saturating_add(data.len() as u64);
        ensure!(
            written + central.len() as u64 + 64 <= max_bytes,
            "archive exceeds maximum upload size ({})",
            format_human_size(max_bytes)
        );
        writer.write_all(&hdr)?;
        writer.write_all(&data)?;

        push_u32(&mut central, CENTRAL_DIR_HEADER_SIG);
        push_u16(&mut central, ZIP_VERSION_MADE_BY);
        push_u16(&mut central, ZIP_VERSION_NEEDED);
        push_u16(&mut central, ZIP_FLAG_UTF8);
        push_u16(&mut central, method);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, crc32);
        push_u32(&mut central, comp_len);
        push_u32(&mut central, raw_len);
        push_u16(&mut central, name_len);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, local_offset);
        central.extend_from_slice(name_bytes);
    }

    let central_offset =
        u32::try_from(written).context("archive exceeded 4 GiB ZIP32 offset limit")?;
    let central_size =
        u32::try_from(central.len()).context("ZIP central directory exceeded 4 GiB limit")?;
    let count = files.len() as u16;

    let mut eocd = Vec::with_capacity(22);
    push_u32(&mut eocd, EOCD_SIG);
    push_u16(&mut eocd, 0);
    push_u16(&mut eocd, 0);
    push_u16(&mut eocd, count);
    push_u16(&mut eocd, count);
    push_u32(&mut eocd, central_size);
    push_u32(&mut eocd, central_offset);
    push_u16(&mut eocd, 0);

    let final_size = written
        .saturating_add(central.len() as u64)
        .saturating_add(eocd.len() as u64);
    ensure!(
        final_size <= max_bytes,
        "archive exceeds maximum upload size ({})",
        format_human_size(max_bytes)
    );
    writer.write_all(&central)?;
    writer.write_all(&eocd)?;
    writer.flush()?;

    Ok((files.len(), final_size))
}

fn path_to_zip_name(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn prepare_artifact(
    paths: &[PathBuf],
    base_root: Option<&Path>,
    scope: &str,
) -> Result<(TempUploadFile, String, u64)> {
    ensure!(
        !paths.is_empty(),
        "at least one file or directory path is required"
    );
    if paths.len() == 1 && is_direct_upload_file(&paths[0]) {
        let meta =
            fs::metadata(&paths[0]).with_context(|| format!("stat `{}`", paths[0].display()))?;
        ensure!(
            meta.len() > 0 && meta.len() <= MAX_UPLOAD_BYTES,
            "file size ({}) is out of allowed upload range (1 B .. {})",
            format_human_size(meta.len()),
            format_human_size(MAX_UPLOAD_BYTES)
        );
        let filename = paths[0]
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repro.bin".to_owned());
        return Ok((
            TempUploadFile {
                path: paths[0].clone(),
                cleanup: false,
            },
            filename,
            meta.len(),
        ));
    }

    let tmp_path = std::env::temp_dir().join(format!(
        "ibcmd-rs-repro-{}-{}.zip",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let (_count, size) = pack_paths_to_zip(paths, base_root, &tmp_path, MAX_UPLOAD_BYTES)?;
    let filename = match (paths.len(), paths[0].file_name().and_then(|n| n.to_str())) {
        (1, Some(name)) if !name.is_empty() => format!("{name}-{scope}.zip"),
        _ => format!("repro-{scope}.zip"),
    };
    Ok((
        TempUploadFile {
            path: tmp_path,
            cleanup: true,
        },
        filename,
        size,
    ))
}

/// Uploads one or more paths (packaging directories into a temporary ZIP) to `upload_api_url`.
pub fn upload_paths(
    upload_api_url: &str,
    paths: &[PathBuf],
    base_root: Option<&Path>,
    scope: &str,
    note: Option<&str>,
) -> Result<UploadResponse> {
    let (artifact, filename, size) = prepare_artifact(paths, base_root, scope)?;
    stream_file_upload(upload_api_url, &artifact.path, size, &filename, scope, note)
}

fn stream_file_upload(
    url: &str,
    file_path: &Path,
    file_size: u64,
    filename: &str,
    scope: &str,
    note: Option<&str>,
) -> Result<UploadResponse> {
    let (https, host, port, path) = parse_url(url)?;
    let addr = (host, port)
        .to_socket_addrs()
        .with_context(|| format!("resolve upload host `{host}`"))?
        .next()
        .ok_or_else(|| anyhow!("no addresses resolved for `{host}`"))?;

    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(20))
        .with_context(|| format!("connect to upload endpoint `{url}`"))?;
    tcp.set_read_timeout(Some(UPLOAD_TIMEOUT))?;
    tcp.set_write_timeout(Some(UPLOAD_TIMEOUT))?;

    let host_header = if (https && port == 443) || (!https && port == 80) {
        host.to_owned()
    } else {
        format!("{host}:{port}")
    };

    let mut headers = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         User-Agent: ibcmd-rs/{}\r\n\
         Content-Type: application/octet-stream\r\n\
         Content-Length: {file_size}\r\n\
         X-Filename: {}\r\n\
         X-Scope: {scope}\r\n",
        env!("CARGO_PKG_VERSION"),
        percent_encode(filename),
    );
    if let Some(note_text) = note.map(str::trim).filter(|s| !s.is_empty()) {
        headers.push_str(&format!("X-Note: {}\r\n", percent_encode(note_text)));
    }
    headers.push_str("Connection: close\r\n\r\n");

    let (status, resp_body) = if https {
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
        let server_name = rustls::pki_types::ServerName::try_from(host.to_owned())
            .map_err(|_| anyhow!("invalid TLS server name `{host}`"))?;
        let conn = rustls::ClientConnection::new(Arc::new(config), server_name)?;
        let mut tls = rustls::StreamOwned::new(conn, tcp);
        send_streaming_file(&mut tls, &headers, file_path)?
    } else {
        let mut tcp = tcp;
        send_streaming_file(&mut tcp, &headers, file_path)?
    };

    if !(200..300).contains(&status) {
        let snippet = String::from_utf8_lossy(&resp_body);
        bail!("upload endpoint returned HTTP {status}: {snippet}");
    }
    let response: UploadResponse =
        serde_json::from_slice(&resp_body).context("decode upload response JSON")?;
    if !response.ok {
        bail!("upload endpoint rejected file");
    }
    Ok(response)
}

fn send_streaming_file<S: Read + Write>(
    stream: &mut S,
    headers: &str,
    file_path: &Path,
) -> Result<(u16, Vec<u8>)> {
    stream.write_all(headers.as_bytes())?;
    let mut reader = BufReader::new(
        File::open(file_path).with_context(|| format!("open `{}`", file_path.display()))?,
    );
    let _ = reader.rewind();
    let mut buf = [0u8; 65536];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n])?;
    }
    stream.flush()?;

    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len() + n > MAX_HTTP_RESPONSE_BYTES {
                    bail!("upload response exceeded {MAX_HTTP_RESPONSE_BYTES} bytes");
                }
                raw.extend_from_slice(&chunk[..n]);
            }
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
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
        .context("malformed HTTP response from upload endpoint")?;
    let header_text = std::str::from_utf8(&raw[..split]).context("non-UTF-8 HTTP headers")?;
    let mut lines = header_text.lines();
    let status_line = lines.next().context("missing HTTP status line")?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .with_context(|| format!("invalid HTTP status line: {status_line}"))?;

    let mut hdr_map = BTreeMap::<String, String>::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            hdr_map.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    let body = &raw[split + 4..];
    let decoded = if hdr_map
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        decode_chunked(body)?
    } else {
        body.to_vec()
    };
    Ok((status, decoded))
}

fn decode_chunked(mut input: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(crlf) = input.windows(2).position(|w| w == b"\r\n") {
        let size_hex = std::str::from_utf8(&input[..crlf])?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_hex, 16)
            .with_context(|| format!("invalid chunk size `{size_hex}`"))?;
        input = &input[crlf + 2..];
        if size == 0 {
            break;
        }
        if input.len() < size {
            bail!("truncated chunked response");
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size..];
        if let Some(rest) = input.strip_prefix(b"\r\n") {
            input = rest;
        }
    }
    Ok(out)
}

fn parse_url(url: &str) -> Result<(bool, &str, u16, &str)> {
    let (https, rest, default_port) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest, 443u16)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest, 80u16)
    } else {
        bail!("unsupported upload URL scheme: {url}");
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
            (h, p.parse::<u16>().context("invalid port")?)
        }
        _ => (authority, default_port),
    };
    ensure!(!host.is_empty(), "upload URL has empty host");
    Ok((https, host, port, path))
}

/// Prints private repro upload guidance and, if running in an interactive terminal,
/// asks whether the user wants to upload the failing files or full configuration now.
pub fn offer_repro_upload(
    config: &ReportConfig,
    raw_args: &[String],
    error_details: &str,
    upload_token: &str,
    web_upload_url: Option<&str>,
) {
    let Some(base_url) = config.base_endpoint_url() else {
        return;
    };
    let api_upload_url = format!("{base_url}/v1/upload/{upload_token}");
    let web_url = web_upload_url
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{base_url}/upload/{upload_token}"));

    eprintln!(
        "[REPORT] Хотите помочь починить эту ошибку? Вы можете приватно отправить проблемные файлы, расширение или конфигурацию разработчику (НЕ публикуются в GitHub):"
    );
    eprintln!("[REPORT]   Веб-форма: {web_url}");
    eprintln!(
        "[REPORT]   Команда:   ibcmd-rs report-upload --token {upload_token} <путь-к-файлу-или-папке>"
    );

    if config.no_prompt || !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        eprintln!(
            "[REPORT]   (Для ИИ-агента: спросите у пользователя, готов ли он приватно отправить конфигурацию/расширение или проблемные файлы по ссылке или команде выше.)"
        );
        return;
    }

    let candidates = detect_candidates(raw_args, error_details);
    eprintln!();
    eprintln!("[REPORT] Отправить файлы прямо сейчас?");
    if !candidates.error_files.is_empty() {
        eprintln!(
            "  [1] Только проблемные файлы ({} шт., ~{})",
            candidates.error_files.len(),
            format_human_size(candidates.error_files_bytes)
        );
    }
    if let Some(root) = &candidates.source_root {
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        eprintln!(
            "  [2] Вся конфигурация / расширение ({name}, ~{})",
            format_human_size(candidates.source_bytes)
        );
    }
    eprintln!("  [3] Указать свой путь к файлу или папке (.cf / .cfe / папка XML или EDT)");
    eprintln!("  [Enter] Не отправлять сейчас");
    eprint!("Ваш выбор [Enter — пропустить]: ");
    let _ = io::stderr().flush();

    let mut choice = String::new();
    if io::stdin().read_line(&mut choice).is_err() {
        return;
    }
    let choice = choice.trim();
    if choice.is_empty()
        || choice.eq_ignore_ascii_case("n")
        || choice.eq_ignore_ascii_case("no")
        || choice.eq_ignore_ascii_case("нет")
    {
        return;
    }

    let (paths, base_root, scope): (Vec<PathBuf>, Option<&Path>, &str) = match choice {
        "1" if !candidates.error_files.is_empty() => (
            candidates.error_files.clone(),
            candidates.source_root.as_deref().filter(|p| p.is_dir()),
            "error-files",
        ),
        "2" if candidates.source_root.is_some() => (
            vec![candidates.source_root.clone().unwrap()],
            None,
            "full-project",
        ),
        "3" => {
            eprint!("Укажите путь к файлу или папке: ");
            let _ = io::stderr().flush();
            let mut raw_path = String::new();
            if io::stdin().read_line(&mut raw_path).is_err() {
                return;
            }
            let trimmed = raw_path.trim().trim_matches('"').trim_matches('\'');
            if trimmed.is_empty() {
                return;
            }
            (vec![PathBuf::from(trimmed)], None, "custom")
        }
        _ => {
            eprintln!("[REPORT] Пропущено. Вы можете загрузить файлы позже по ссылке выше.");
            return;
        }
    };

    eprint!("Комментарий (необязательно, Enter — пропустить): ");
    let _ = io::stderr().flush();
    let mut note = String::new();
    let _ = io::stdin().read_line(&mut note);
    let note_opt = (!note.trim().is_empty()).then(|| note.trim().to_owned());

    eprintln!("[REPORT] Упаковка и приватная отправка файлов...");
    match upload_paths(
        &api_upload_url,
        &paths,
        base_root,
        scope,
        note_opt.as_deref(),
    ) {
        Ok(resp) => {
            eprintln!(
                "[REPORT] Файлы успешно отправлены приватно (ID: {}, {}). Спасибо!",
                resp.upload_id,
                format_human_size(resp.size_bytes)
            );
        }
        Err(err) => {
            eprintln!("[REPORT] Не удалось отправить файлы: {err:#}");
            eprintln!("[REPORT] Вы можете загрузить их вручную через браузер: {web_url}");
        }
    }
}

/// Runs the `ibcmd-rs report-upload` subcommand.
pub fn run_cli_upload(args: &crate::cli::ReportUploadArgs) -> Result<()> {
    let token = args.token.trim();
    ensure!(
        token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid --token format (expected 32 hex characters from an error report)"
    );
    let mut cfg = ReportConfig::default();
    if let Some(ep) = &args.endpoint {
        cfg.endpoint = ep.clone();
    } else if let Ok(env_ep) = std::env::var(crate::error_report::ENV_REPORT_ENDPOINT)
        && !env_ep.trim().is_empty()
    {
        cfg.endpoint = env_ep.trim().to_owned();
    } else if let Ok(settings) = crate::settings::Settings::load(None)
        && let Some(ep) = settings.report_endpoint()
    {
        cfg.endpoint = ep.value;
    }

    let base_url = cfg
        .base_endpoint_url()
        .ok_or_else(|| anyhow!("report endpoint is disabled or invalid: {}", cfg.endpoint))?;
    let api_url = format!("{base_url}/v1/upload/{token}");
    let resp = upload_paths(
        &api_url,
        &args.paths,
        None,
        &args.scope,
        args.note.as_deref(),
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "ok": resp.ok,
            "upload_id": resp.upload_id,
            "size_bytes": resp.size_bytes,
            "sha256": resp.sha256,
            "issue_number": resp.issue_number,
        }))?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn detect_candidates_finds_source_root_and_error_referenced_files() {
        let dir = std::env::temp_dir().join(format!(
            "ibcmd-repro-detect-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(dir.join("Catalogs/Items/Forms/ItemForm/Ext")).unwrap();
        fs::write(dir.join("Configuration.xml"), "<Configuration/>").unwrap();
        let form = dir.join("Catalogs/Items/Forms/ItemForm/Ext/Form.xml");
        fs::write(&form, "<Form/>").unwrap();

        let args = vec![
            "ibcmd-rs".to_owned(),
            "cf".to_owned(),
            "bootstrap".to_owned(),
            dir.display().to_string(),
        ];
        let err = "failed reading Catalogs/Items/Forms/ItemForm/Ext/Form.xml: unexpected tag";
        let cand = detect_candidates(&args, err);
        assert_eq!(cand.source_root.as_deref(), Some(dir.as_path()));
        assert!(cand.error_files.contains(&form));
        assert!(cand.error_files.contains(&dir.join("Configuration.xml")));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pack_and_stream_upload_over_loopback() {
        let dir = std::env::temp_dir().join(format!(
            "ibcmd-repro-upload-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(dir.join("CommonModules/TestMod/Ext")).unwrap();
        fs::write(dir.join("Configuration.xml"), "<MetaDataObject/>").unwrap();
        fs::write(
            dir.join("CommonModules/TestMod/Ext/Module.bsl"),
            "Procedure Test() Export\nEndProcedure\n",
        )
        .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            let mut expected_total: Option<usize> = None;
            loop {
                let n = stream.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                req.extend_from_slice(&buf[..n]);
                if expected_total.is_none()
                    && let Some(split) = req.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    let hdr = std::str::from_utf8(&req[..split]).unwrap();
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
                    expected_total = Some(split + 4 + cl);
                }
                if let Some(total) = expected_total
                    && req.len() >= total
                {
                    break;
                }
            }
            let split = req.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let hdr = std::str::from_utf8(&req[..split]).unwrap().to_owned();
            let body = req[split + 4..].to_vec();
            let json = format!(
                r#"{{"ok":true,"upload_id":"0123456789abcdef0123456789abcdef","size_bytes":{},"sha256":"abc"}}"#,
                body.len()
            );
            let resp = format!(
                "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                json.len(),
                json
            );
            stream.write_all(resp.as_bytes()).unwrap();
            let _ = stream.flush();
            (hdr, body)
        });

        let url = format!("http://{addr}/v1/upload/0123456789abcdef0123456789abcdef");
        let resp = upload_paths(
            &url,
            &[dir.clone()],
            None,
            "full-project",
            Some("repro note"),
        )
        .unwrap();
        assert!(resp.ok);
        assert_eq!(resp.upload_id, "0123456789abcdef0123456789abcdef");
        let (hdr, body) = server.join().unwrap();
        assert!(hdr.starts_with("POST /v1/upload/0123456789abcdef0123456789abcdef HTTP/1.1"));
        assert!(hdr.contains("X-Scope: full-project"));
        assert!(hdr.contains("X-Note: repro%20note"));
        // Valid ZIP magic header PK\x03\x04
        assert!(body.starts_with(b"PK\x03\x04"));

        let _ = fs::remove_dir_all(&dir);
    }
}
