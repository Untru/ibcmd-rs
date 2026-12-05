//! Read-only access to the SQL Server 8.3.27 configuration-extension registry.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, anyhow};
use ibcmd_schema::extension_registry::{ExtensionRegistryLayout as L, SqlExtensionStorageLayout};
use serde::Serialize;

use crate::cli::MssqlExtensionListArgs;
use crate::sql::{SqlBackend, SqlExec, SqlOptions};

#[cfg(test)]
const EXTENSION_INFO_MAGIC_8_3_27: [u8; 4] = L::MAGIC;
#[cfg(test)]
const ENVELOPE_PREFIX_BYTES: usize = L::PREFIX_BYTES;
const MAX_EXTENSION_NAME_BYTES: usize = SqlExtensionStorageLayout::EXTENSION_NAME_UTF16_UNITS * 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MssqlExtensionListReport {
    pub schema_version: u32,
    pub storage_profile: &'static str,
    pub database: String,
    pub extensions: Vec<MssqlExtensionInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MssqlExtensionInfo {
    #[serde(skip)]
    pub(crate) physical_registry_id: [u8; 16],
    #[serde(skip)]
    pub(crate) registry_version: [u8; 8],
    #[serde(skip)]
    pub(crate) zipped_info: Vec<u8>,
    pub registry_id: String,
    pub name: String,
    pub version: String,
    pub order: i64,
    pub active: bool,
    pub purpose: MssqlExtensionPurpose,
    pub scope: MssqlExtensionScope,
    pub safe_mode: MssqlExtensionField<bool>,
    pub security_profile_name: MssqlExtensionField<String>,
    pub unsafe_action_protection: MssqlExtensionField<bool>,
    pub used_in_distributed_infobase: bool,
    pub update_timestamp: String,
    pub active_cas_root: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "availability", content = "value", rename_all = "kebab-case")]
pub enum MssqlExtensionField<T> {
    Available(T),
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MssqlExtensionPurpose {
    Patch,
    Customization,
    AddOn,
}

impl MssqlExtensionPurpose {
    fn decode(value: i64) -> std::result::Result<Self, ExtensionRegistryDecodeError> {
        match value {
            0 => Ok(Self::Patch),
            1 => Ok(Self::Customization),
            2 => Ok(Self::AddOn),
            value => Err(ExtensionRegistryDecodeError::UnsupportedPurpose(value)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MssqlExtensionScope {
    DataSeparation,
    Infobase,
}

impl MssqlExtensionScope {
    fn decode(value: i64) -> std::result::Result<Self, ExtensionRegistryDecodeError> {
        match value {
            0 => Ok(Self::DataSeparation),
            1 => Ok(Self::Infobase),
            value => Err(ExtensionRegistryDecodeError::UnsupportedScope(value)),
        }
    }
}

pub(crate) use ibcmd_mssql_extensions::registry::decode_file_extension_zipped_info;
pub use ibcmd_mssql_extensions::registry::{
    DecodedExtensionZippedInfo, ExtensionRegistryDecodeError, decode_extension_zipped_info,
};

/// Rewrite only the separately encoded registry Version field. The complete
/// envelope is decoded on both sides; names, security flags and trailer survive.
pub(crate) fn replace_extension_registry_version(bytes: &[u8], version: &str) -> Result<Vec<u8>> {
    decode_extension_zipped_info(bytes)?;
    if version.len() > u8::MAX as usize {
        anyhow::bail!("extension registry Version exceeds its native encoding");
    }
    let range = registry_version_range(bytes)?;
    let start = range.start;
    let end = range.end;
    let mut output = bytes[..start].to_vec();
    if version.is_empty() {
        output.push(L::EMPTY_STRING_MARKER);
    } else {
        output.extend([L::UTF8_MARKER, version.len() as u8]);
        output.extend_from_slice(version.as_bytes());
    }
    output.extend_from_slice(&bytes[end..]);
    let decoded = decode_extension_zipped_info(&output)?;
    if decoded.version != version {
        anyhow::bail!("registry Version rewrite failed its decoder");
    }
    Ok(output)
}

/// Restore the original encoded Version field, retaining the current root,
/// rowversion and flags. UTF-8 and empty fields keep their native bytes.
pub(crate) fn restore_extension_registry_version(bytes: &[u8], prior: &[u8]) -> Result<Vec<u8>> {
    decode_extension_zipped_info(bytes)?;
    let expected = decode_extension_zipped_info(prior)?;
    let range = registry_version_range(bytes)?;
    let previous = registry_version_range(prior)?;
    let mut output = bytes[..range.start].to_vec();
    output.extend_from_slice(&prior[previous]);
    output.extend_from_slice(&bytes[range.end..]);
    if decode_extension_zipped_info(&output)?.version != expected.version {
        anyhow::bail!("registry Version restore failed its decoder");
    }
    Ok(output)
}

fn registry_version_range(bytes: &[u8]) -> Result<std::ops::Range<usize>> {
    Ok(ibcmd_mssql_extensions::registry::extension_registry_version_range(bytes)?)
}

struct RawExtensionRegistryRow {
    registry_id: String,
    registry_version: String,
    name: String,
    extension_order: i64,
    purpose: i64,
    scope: i64,
    used_in_distributed_infobase: bool,
    update_timestamp: String,
    zipped_info: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionRegistryTransportError {
    MissingSqlPassword { user: String, environment: String },
    InvalidPreflight,
    TooManyRows { actual: usize, maximum: usize },
    NameTooLarge { actual: usize, maximum: usize },
    BlobTooLarge { actual: usize, maximum: usize },
    ReportTooLarge { actual: usize, maximum: usize },
    InvalidRow { line: usize },
}

impl std::fmt::Display for ExtensionRegistryTransportError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingSqlPassword { user, environment } => write!(
                formatter,
                "SQL login {user:?} requires --sql-pwd or non-empty environment variable {environment}"
            ),
            Self::InvalidPreflight => {
                formatter.write_str("invalid _ExtensionsInfo preflight result")
            }
            Self::TooManyRows { actual, maximum } => write!(
                formatter,
                "_ExtensionsInfo has {actual} rows; maximum supported is {maximum}"
            ),
            Self::NameTooLarge { actual, maximum } => write!(
                formatter,
                "extension name is {actual} bytes; maximum supported is {maximum}"
            ),
            Self::BlobTooLarge { actual, maximum } => write!(
                formatter,
                "_ExtensionZippedInfo is {actual} bytes; maximum supported is {maximum}"
            ),
            Self::ReportTooLarge { actual, maximum } => write!(
                formatter,
                "extension registry transport is {actual} bytes; maximum supported is {maximum}"
            ),
            Self::InvalidRow { line } => write!(formatter, "invalid extension registry row {line}"),
        }
    }
}

impl std::error::Error for ExtensionRegistryTransportError {}

pub fn list_extensions(args: &MssqlExtensionListArgs) -> Result<MssqlExtensionListReport> {
    let password = resolve_password(args)?;
    let sql = SqlExec::from_options(SqlOptions {
        sqlcmd: args.sqlcmd.as_deref(),
        bcp: None,
        server: &args.server,
        user: args.sql_user.as_deref(),
        password: password.as_deref(),
        password_env: &args.sql_pwd_env,
        trust_server_certificate: args.sqlcmd_trust_cert,
    })?;
    list_extensions_on(&sql, &args.database)
}

/// The registry of the extensions on a client that exists (the own apply's, say).
pub(crate) fn list_extensions_on(
    sql: &SqlExec,
    database: &str,
) -> Result<MssqlExtensionListReport> {
    let preflight = registry_lines(sql, &extension_registry_preflight_query(database))?;
    let bounds = parse_preflight(&preflight)?;
    validate_preflight(bounds)?;
    let lines = registry_lines(sql, &extension_registry_rows_query(database))?;
    let mut rows = Vec::new();
    rows.try_reserve_exact(lines.len())
        .context("cannot allocate extension registry rows")?;
    for (index, fields) in lines.iter().enumerate() {
        crate::cancel::check()?;
        rows.push(registry_row_from_fields(index + 1, fields)?);
    }
    if rows.len() != bounds.rows {
        return Err(ExtensionRegistryTransportError::InvalidPreflight.into());
    }
    let extensions = rows
        .into_iter()
        .map(decode_registry_row)
        .collect::<Result<Vec<_>>>()?;
    Ok(MssqlExtensionListReport {
        schema_version: 1,
        // Keep the schema-v1 public value stable for existing JSON consumers.
        // The same read envelope is evidenced on 8.5, but renaming this field
        // requires a future schema-version bump.
        storage_profile: "mssql-extensions-info-8.3.27",
        database: database.to_owned(),
        extensions,
    })
}

fn decode_registry_row(row: RawExtensionRegistryRow) -> Result<MssqlExtensionInfo> {
    let bytes = decode_hex(&row.zipped_info)
        .map_err(anyhow::Error::new)
        .with_context(|| format!("cannot decode _ExtensionZippedInfo for {:?}", row.name))?;
    let decoded = decode_extension_zipped_info(&bytes)
        .map_err(anyhow::Error::new)
        .with_context(|| format!("cannot decode _ExtensionZippedInfo for {:?}", row.name))?;
    let registry_id_bytes = decode_hex(&row.registry_id).map_err(anyhow::Error::new)?;
    let physical_registry_id: [u8; 16] =
        registry_id_bytes.try_into().map_err(|bytes: Vec<u8>| {
            ExtensionRegistryDecodeError::InvalidRegistryIdLength(bytes.len())
        })?;
    let version_bytes = decode_hex(&row.registry_version).map_err(anyhow::Error::new)?;
    let registry_version: [u8; 8] = version_bytes
        .try_into()
        .map_err(|_| anyhow!("invalid _ExtensionsInfo._Version length for {:?}", row.name))?;
    let registry_id = decode_registry_uuid(&row.registry_id)
        .map_err(anyhow::Error::new)
        .with_context(|| format!("cannot decode _IDRRef for {:?}", row.name))?;
    Ok(MssqlExtensionInfo {
        physical_registry_id,
        registry_version,
        zipped_info: bytes,
        registry_id,
        name: row.name,
        version: decoded.version,
        order: row.extension_order,
        active: decoded.active,
        purpose: MssqlExtensionPurpose::decode(row.purpose)?,
        scope: MssqlExtensionScope::decode(row.scope)?,
        safe_mode: MssqlExtensionField::Available(decoded.safe_mode),
        security_profile_name: MssqlExtensionField::Available(decoded.security_profile_name),
        unsafe_action_protection: MssqlExtensionField::Available(decoded.unsafe_action_protection),
        used_in_distributed_infobase: row.used_in_distributed_infobase,
        update_timestamp: row.update_timestamp,
        active_cas_root: decoded.active_cas_root,
    })
}

/// Convert a 1C `binary(16)` reference to its canonical UUID spelling.
pub fn decode_registry_uuid(
    value: &str,
) -> std::result::Result<String, ExtensionRegistryDecodeError> {
    let bytes = decode_hex(value)?;
    if bytes.len() != 16 {
        return Err(ExtensionRegistryDecodeError::InvalidRegistryIdLength(
            bytes.len(),
        ));
    }
    // SQL stores the UUID as node(8), clock sequence(2), time-mid(2),
    // time-low(4), with each component already in network byte order.
    let canonical = [
        &bytes[12..16],
        &bytes[10..12],
        &bytes[8..10],
        &bytes[0..2],
        &bytes[2..8],
    ];
    Ok(format!(
        "{}-{}-{}-{}-{}",
        hex_lower(canonical[0]),
        hex_lower(canonical[1]),
        hex_lower(canonical[2]),
        hex_lower(canonical[3]),
        hex_lower(canonical[4])
    ))
}

#[derive(Clone, Copy)]
struct RegistryBounds {
    rows: usize,
    max_name_bytes: usize,
    max_blob_bytes: usize,
}

fn extension_registry_preflight_query(database: &str) -> String {
    format!(
        "SET NOCOUNT ON; SELECT COUNT_BIG(*), COALESCE(MAX(DATALENGTH(_ExtName)),0), \
         COALESCE(MAX(DATALENGTH(_ExtensionZippedInfo)),0) FROM {}.dbo._ExtensionsInfo;",
        quote_identifier(database)
    )
}

fn extension_registry_rows_query(database: &str) -> String {
    let database = quote_identifier(database);
    format!(
        "SET NOCOUNT ON; DECLARE @year_offset int, @offset_count bigint; \
         SELECT @offset_count=COUNT_BIG(*), @year_offset=MIN(CONVERT(int, Offset)) \
         FROM {database}.dbo._YearOffset; \
         IF @offset_count <> 1 OR @year_offset IS NULL \
             THROW 50000, 'Invalid infobase year offset', 1; \
         SELECT LOWER(CONVERT(varchar(32), _IDRRef, 2)), \
         LOWER(CONVERT(varchar(16), CONVERT(varbinary(8), _Version), 2)), \
         CONVERT(varchar(max), CONVERT(varbinary(max), _ExtName), 2), \
         DATALENGTH(_ExtName), \
         CONVERT(bigint, _ExtensionOrder), CONVERT(bigint, _ExtensionUsePurpose), \
         CONVERT(bigint, _ExtensionScope), \
         CASE WHEN _UsedInDistributedInfoBase=0x00 THEN 0 ELSE 1 END, \
         CONVERT(varchar(33), DATEADD(year, -@year_offset, _UpdateTime), 126), \
         CONVERT(varchar(max), _ExtensionZippedInfo, 2), \
         DATALENGTH(_ExtensionZippedInfo) \
         FROM {database}.dbo._ExtensionsInfo ORDER BY _ExtensionOrder, _ExtName;"
    )
}

fn quote_identifier(value: &str) -> String {
    format!("[{}]", value.replace(']', "]]"))
}

fn resolve_password(args: &MssqlExtensionListArgs) -> Result<Option<String>> {
    resolve_password_with(args, |name| std::env::var(name).ok())
}

fn resolve_password_with(
    args: &MssqlExtensionListArgs,
    environment: impl FnOnce(&str) -> Option<String>,
) -> Result<Option<String>> {
    let Some(user) = args.sql_user.as_ref() else {
        return Ok(None);
    };
    args.sql_pwd
        .as_ref()
        .filter(|value| !value.is_empty())
        .cloned()
        .or_else(|| environment(&args.sql_pwd_env).filter(|value| !value.is_empty()))
        .map(Some)
        .ok_or_else(|| {
            ExtensionRegistryTransportError::MissingSqlPassword {
                user: user.clone(),
                environment: args.sql_pwd_env.clone(),
            }
            .into()
        })
}

/// The registry query's result, one list of trimmed fields per row: typed
/// values through the built-in client, or the `|`-separated lines of
/// `sqlcmd -h -1 -W` with `--sqlcmd`.
fn registry_lines(sql: &SqlExec, query: &str) -> Result<Vec<Vec<String>>> {
    let mut lines = Vec::new();
    match sql.backend() {
        SqlBackend::Client(client) => {
            client.read_rows(query, &[], &mut |row| {
                crate::cancel::check()?;
                let mut fields = Vec::new();
                fields
                    .try_reserve_exact(row.values.len())
                    .context("cannot allocate registry fields")?;
                for value in row.values {
                    fields.push(registry_text(value.to_text().trim())?);
                }
                lines
                    .try_reserve(1)
                    .context("cannot allocate registry result rows")?;
                lines.push(fields);
                Ok(())
            })?;
        }
        SqlBackend::Tools(tools) => {
            let stdout = run_sqlcmd(
                &tools.sqlcmd,
                sql.server(),
                sql.user(),
                sql.password(),
                sql.trust_server_certificate(),
                query,
            )?;
            for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
                crate::cancel::check()?;
                let mut fields = Vec::new();
                for field in line.split('|') {
                    fields
                        .try_reserve(1)
                        .context("cannot allocate registry fields")?;
                    fields.push(registry_text(field.trim())?);
                }
                lines
                    .try_reserve(1)
                    .context("cannot allocate registry result rows")?;
                lines.push(fields);
            }
        }
    }
    Ok(lines)
}

fn registry_text(value: &str) -> Result<String> {
    let mut output = String::new();
    output
        .try_reserve_exact(value.len())
        .context("cannot allocate registry text")?;
    output.push_str(value);
    Ok(output)
}

fn run_sqlcmd(
    executable: &Path,
    server: &str,
    user: Option<&str>,
    password: Option<&str>,
    trust_server_certificate: bool,
    sql: &str,
) -> Result<String> {
    let mut command = Command::new(executable);
    command.arg("-S").arg(server);
    if let Some(user) = user {
        command.arg("-U").arg(user);
        if let Some(password) = password {
            command.env("SQLCMDPASSWORD", password);
        }
    } else {
        command.arg("-E");
    }
    if trust_server_certificate {
        command.arg("-C");
    }
    let output = command
        .arg("-f")
        .arg("65001")
        .arg("-b")
        .arg("-w")
        .arg("16384")
        .arg("-h")
        .arg("-1")
        .arg("-y")
        .arg("0")
        .arg("-Y")
        .arg("0")
        .arg("-s")
        .arg("|")
        .arg("-Q")
        .arg(sql)
        .output()
        .with_context(|| format!("failed to launch sqlcmd at {}", executable.display()))?;
    if !output.status.success() {
        return Err(anyhow!(
            "sqlcmd failed: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn parse_preflight(lines: &[Vec<String>]) -> Result<RegistryBounds> {
    let values = lines
        .first()
        .ok_or(ExtensionRegistryTransportError::InvalidPreflight)?;
    if values.len() != 3 {
        return Err(ExtensionRegistryTransportError::InvalidPreflight.into());
    }
    Ok(RegistryBounds {
        rows: values[0]
            .parse()
            .map_err(|_| ExtensionRegistryTransportError::InvalidPreflight)?,
        max_name_bytes: values[1]
            .parse()
            .map_err(|_| ExtensionRegistryTransportError::InvalidPreflight)?,
        max_blob_bytes: values[2]
            .parse()
            .map_err(|_| ExtensionRegistryTransportError::InvalidPreflight)?,
    })
}

fn validate_preflight(bounds: RegistryBounds) -> Result<()> {
    if bounds.max_name_bytes > MAX_EXTENSION_NAME_BYTES {
        return Err(ExtensionRegistryTransportError::NameTooLarge {
            actual: bounds.max_name_bytes,
            maximum: MAX_EXTENSION_NAME_BYTES,
        }
        .into());
    }
    // These are actual native scalar/host representation bounds, not quotas
    // on how many valid records a registry or report may contain.
    bounds
        .rows
        .checked_mul(std::mem::size_of::<RawExtensionRegistryRow>())
        .context("registry row storage size overflows usize")?;
    bounds
        .max_name_bytes
        .checked_mul(2)
        .context("registry name hex size overflows usize")?;
    bounds
        .max_blob_bytes
        .checked_mul(2)
        .context("registry binary hex size overflows usize")?;
    Ok(())
}

fn registry_row_from_fields(
    line_number: usize,
    fields: &[String],
) -> Result<RawExtensionRegistryRow> {
    if fields.len() != 11 {
        return Err(ExtensionRegistryTransportError::InvalidRow { line: line_number }.into());
    }
    let invalid = || ExtensionRegistryTransportError::InvalidRow { line: line_number };
    let name_bytes: usize = fields[3].parse().map_err(|_| invalid())?;
    let blob_bytes: usize = fields[10].parse().map_err(|_| invalid())?;
    if name_bytes > MAX_EXTENSION_NAME_BYTES {
        return Err(ExtensionRegistryTransportError::NameTooLarge {
            actual: name_bytes,
            maximum: MAX_EXTENSION_NAME_BYTES,
        }
        .into());
    }
    if fields[0].len() != 32
        || fields[1].len() != 16
        || fields[2].len() != name_bytes.checked_mul(2).ok_or_else(invalid)?
        || fields[9].len() != blob_bytes.checked_mul(2).ok_or_else(invalid)?
    {
        return Err(invalid().into());
    }
    Ok(RawExtensionRegistryRow {
        registry_id: fields[0].to_owned(),
        registry_version: fields[1].to_owned(),
        name: decode_utf16_hex(&fields[2]).map_err(|_| invalid())?,
        extension_order: fields[4].parse().map_err(|_| invalid())?,
        purpose: fields[5].parse().map_err(|_| invalid())?,
        scope: fields[6].parse().map_err(|_| invalid())?,
        used_in_distributed_infobase: match fields[7].as_str() {
            "0" => false,
            "1" => true,
            _ => return Err(invalid().into()),
        },
        update_timestamp: fields[8].to_owned(),
        zipped_info: fields[9].to_owned(),
    })
}

fn decode_utf16_hex(value: &str) -> std::result::Result<String, ExtensionRegistryDecodeError> {
    let bytes = decode_hex(value)?;
    if !bytes.len().is_multiple_of(2) {
        return Err(ExtensionRegistryDecodeError::InvalidHex);
    }
    let units = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect::<Vec<_>>();
    String::from_utf16(&units).map_err(|_| ExtensionRegistryDecodeError::InvalidHex)
}

fn decode_hex(value: &str) -> std::result::Result<Vec<u8>, ExtensionRegistryDecodeError> {
    if !value.len().is_multiple_of(2) {
        return Err(ExtensionRegistryDecodeError::InvalidHex);
    }
    value
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let high = hex_digit(pair[0])?;
            let low = hex_digit(pair[1])?;
            Ok((high << 4) | low)
        })
        .collect()
}

fn hex_digit(value: u8) -> std::result::Result<u8, ExtensionRegistryDecodeError> {
    match value {
        b'0'..=b'9' => Ok(value - b'0'),
        b'a'..=b'f' => Ok(value - b'a' + 10),
        b'A'..=b'F' => Ok(value - b'A' + 10),
        _ => Err(ExtensionRegistryDecodeError::InvalidHex),
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        result.push(HEX[usize::from(byte >> 4)] as char);
        result.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    result
}

pub fn render_extension_table(report: &MssqlExtensionListReport) -> String {
    let mut output = String::new();
    for extension in &report.extensions {
        let _ = writeln!(
            output,
            "order={} active={} safe={} unsafe={} distributed={} purpose={} scope={} version={} name={} cas_root={} updated={} security_profile={}",
            extension.order,
            yes_no(extension.active),
            render_bool_field(&extension.safe_mode),
            render_bool_field(&extension.unsafe_action_protection),
            yes_no(extension.used_in_distributed_infobase),
            purpose_name(extension.purpose),
            scope_name(extension.scope),
            serde_json::to_string(&extension.version).expect("string JSON cannot fail"),
            serde_json::to_string(&extension.name).expect("string JSON cannot fail"),
            extension.active_cas_root,
            extension.update_timestamp,
            render_string_field(&extension.security_profile_name)
        );
    }
    output
}

fn render_bool_field(value: &MssqlExtensionField<bool>) -> &'static str {
    match value {
        MssqlExtensionField::Available(value) => yes_no(*value),
        MssqlExtensionField::Unavailable => "unavailable",
    }
}

fn render_string_field(value: &MssqlExtensionField<String>) -> String {
    match value {
        MssqlExtensionField::Available(value) => {
            serde_json::to_string(value).expect("string JSON cannot fail")
        }
        MssqlExtensionField::Unavailable => "unavailable".to_owned(),
    }
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

fn purpose_name(value: MssqlExtensionPurpose) -> &'static str {
    match value {
        MssqlExtensionPurpose::Patch => "patch",
        MssqlExtensionPurpose::Customization => "customization",
        MssqlExtensionPurpose::AddOn => "add-on",
    }
}

fn scope_name(value: MssqlExtensionScope) -> &'static str {
    match value {
        MssqlExtensionScope::DataSeparation => "data-separation",
        MssqlExtensionScope::Infobase => "infobase",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn normal_registry_preflight_accepts_counts_beyond_former_transport_quotas() {
        super::validate_preflight(super::RegistryBounds {
            rows: 1025,
            max_name_bytes: 510,
            max_blob_bytes: 4001,
        })
        .unwrap();
    }

    #[test]
    fn normal_registry_query_does_not_truncate_rows_or_binary_hex() {
        let sql = super::extension_registry_rows_query("lab");
        assert!(!sql.contains("TOP ("));
        assert!(sql.contains("CONVERT(varchar(max), _ExtensionZippedInfo, 2)"));
        assert!(sql.contains("CONVERT(varbinary(max), _ExtName)"));
    }

    #[test]
    fn normal_registry_preflight_preserves_the_actual_sql_extension_name_width() {
        assert!(
            super::validate_preflight(super::RegistryBounds {
                rows: 1,
                max_name_bytes: 510,
                max_blob_bytes: 1,
            })
            .is_ok()
        );
        assert!(
            super::validate_preflight(super::RegistryBounds {
                rows: 1,
                max_name_bytes: 512,
                max_blob_bytes: 1,
            })
            .is_err()
        );
    }
    use super::*;
    use std::path::PathBuf;

    const SERVICE_DESK_HEX: &str = "43C29A14E1A4957CD700E47CEA9AD20E66D489F9E5B0BAC2A19A080000000000015EC281819A437B2223222C38373032343733382D666332612D343433362D616461312D6466373964333935633432342C0A7B312C227275222C22536572766963654465736B227D0A7D9A07312E372E302E30828120";
    const DEMO_EMPTY_HEX: &str = "43C29A144D6D417AD243F0CB8ECC3969CBD7AA2B429FD1AFA19A0800000001000000008181974F7B002200230022002C00380037003000320034003700330038002D0066006300320061002D0034003400330036002D0061006400610031002D006400660037003900640033003900350063003400320034002C000A007B0031002C0022007200750022002C002200140435043C043E043A0020001F044304410442043E043504200040043004410448043804400435043D043804350422007D000A007D009A07312E302E312E31828120";
    const AI_AGENT_EMPTY_VERSION_HEX: &str = "43C29A144A5D722F8572778E07ECD4315F5A4612EF27BC54A19A0800000000000127F28181973F7B002200230022002C00380037003000320034003700330038002D0066006300320061002D0034003400330036002D0061006400610031002D006400660037003900640033003900350063003400320034002C000A007B0031002C0022007200750022002C002200100418041004330435043D04420422007D000A007D0081828220";

    #[test]
    fn review_579_recovery_preserves_supported_versions_and_rejects_unknown_encoding() {
        let original = decode_hex(
            include_str!(
                "../tests/fixtures/native-evidence/extension-apply-851150/registry-before.hex"
            )
            .trim(),
        )
        .unwrap();
        let range = registry_version_range(&original).unwrap();
        let long = "Версия".repeat(25);
        let units = long.encode_utf16().collect::<Vec<_>>();
        assert!(long.len() > u8::MAX as usize);
        let mut utf16 = vec![L::UTF16_MARKER, units.len() as u8];
        for unit in units {
            utf16.extend(unit.to_le_bytes());
        }
        let mut unsupported = original[..range.start].to_vec();
        unsupported.extend(utf16);
        unsupported.extend_from_slice(&original[range.end..]);
        assert!(restore_extension_registry_version(&original, &unsupported).is_err());
        let mut longest_utf8 = vec![L::UTF8_MARKER, u8::MAX];
        longest_utf8.extend(std::iter::repeat_n(b'9', u8::MAX as usize));
        for encoded in [
            vec![L::EMPTY_STRING_MARKER],
            original[range.clone()].to_vec(),
            longest_utf8,
        ] {
            let mut prior = original[..range.start].to_vec();
            prior.extend_from_slice(&encoded);
            prior.extend_from_slice(&original[range.end..]);
            let mut current = replace_extension_registry_version(&prior, "2.0.0.0").unwrap();
            current[4..24].fill(0x55);
            let current_range = registry_version_range(&current).unwrap();
            let expected = [
                current[..current_range.start].to_vec(),
                encoded,
                current[current_range.end..].to_vec(),
            ]
            .concat();
            let restored = restore_extension_registry_version(&current, &prior).unwrap();
            assert_eq!(restored, expected);
            assert_eq!(
                decode_extension_zipped_info(&restored).unwrap().version,
                decode_extension_zipped_info(&prior).unwrap().version
            );
            assert!(
                restore_extension_registry_version(&current, &prior[..prior.len() - 1]).is_err()
            );
            assert!(restore_extension_registry_version(&[], &prior).is_err());
        }
    }

    #[test]
    fn decodes_observed_8_3_27_utf8_registry_fixture() {
        let decoded = decode_extension_zipped_info(&decode_hex(SERVICE_DESK_HEX).unwrap()).unwrap();
        assert_eq!(
            decoded.active_cas_root,
            "e1a4957cd700e47cea9ad20e66d489f9e5b0bac2"
        );
        assert_eq!(decoded.version, "1.7.0.0");
        assert!(decoded.active);
        assert!(!decoded.safe_mode);
        assert!(!decoded.unsafe_action_protection);
    }

    #[test]
    fn decodes_observed_8_3_27_utf16_metadata_fixture_without_reading_metadata() {
        let decoded = decode_extension_zipped_info(&decode_hex(DEMO_EMPTY_HEX).unwrap()).unwrap();
        assert_eq!(
            decoded.active_cas_root,
            "4d6d417ad243f0cb8ecc3969cbd7aa2b429fd1af"
        );
        assert_eq!(decoded.version, "1.0.1.1");
        assert!(decoded.active);
        assert!(!decoded.safe_mode);
    }

    #[test]
    fn decodes_evidenced_empty_version_at_exact_field_position() {
        let decoded =
            decode_extension_zipped_info(&decode_hex(AI_AGENT_EMPTY_VERSION_HEX).unwrap()).unwrap();
        assert_eq!(decoded.version, "");
        assert!(decoded.active);
    }

    #[test]
    fn decodes_true_security_boolean_markers() {
        let mut bytes = decode_hex(SERVICE_DESK_HEX).unwrap();
        bytes[ENVELOPE_PREFIX_BYTES..ENVELOPE_PREFIX_BYTES + L::UNSAFE_ENABLED_HEADER.len()]
            .copy_from_slice(&L::UNSAFE_ENABLED_HEADER);
        bytes[ENVELOPE_PREFIX_BYTES + L::SAFE_MODE] = 0x82;
        let decoded = decode_extension_zipped_info(&bytes).unwrap();
        assert!(decoded.safe_mode);
        assert!(decoded.unsafe_action_protection);
        assert!(decoded.security_profile_name.is_empty());
    }

    #[test]
    fn version_rewrite_preserves_variable_security_profile_bytes() {
        let mut original = decode_hex(SERVICE_DESK_HEX).unwrap();
        let offset = ENVELOPE_PREFIX_BYTES + L::SECURITY_PROFILE;
        let mut encoded = vec![L::UTF8_MARKER, 5];
        encoded.extend_from_slice(b"Probe");
        original.splice(offset..offset + 1, encoded);
        let range = registry_version_range(&original).unwrap();
        let changed = replace_extension_registry_version(&original, "2.0.0.0").unwrap();
        let decoded = decode_extension_zipped_info(&changed).unwrap();
        assert_eq!(decoded.version, "2.0.0.0");
        assert_eq!(decoded.security_profile_name, "Probe");
        assert_eq!(&changed[..range.start], &original[..range.start]);
        assert_eq!(
            restore_extension_registry_version(&changed, &original).unwrap(),
            original
        );
    }

    #[test]
    fn rejects_unknown_shape_instead_of_guessing() {
        let mut bytes = decode_hex(SERVICE_DESK_HEX).unwrap();
        bytes[0] = 0xff;
        assert!(matches!(
            decode_extension_zipped_info(&bytes),
            Err(ExtensionRegistryDecodeError::UnsupportedMagic(_))
        ));
        bytes = decode_hex(SERVICE_DESK_HEX).unwrap();
        bytes[ENVELOPE_PREFIX_BYTES] = 0xff;
        assert!(matches!(
            decode_extension_zipped_info(&bytes),
            Err(ExtensionRegistryDecodeError::UnsupportedEnvelopeHeader)
        ));
        bytes = decode_hex(SERVICE_DESK_HEX).unwrap();
        bytes[ENVELOPE_PREFIX_BYTES + 13] = 0xff;
        assert!(matches!(
            decode_extension_zipped_info(&bytes),
            Err(ExtensionRegistryDecodeError::UnsupportedMetadataEncoding(
                0xff
            ))
        ));
        bytes = decode_hex(SERVICE_DESK_HEX).unwrap();
        bytes[ENVELOPE_PREFIX_BYTES + 14] = 0xff;
        assert!(matches!(
            decode_extension_zipped_info(&bytes),
            Err(ExtensionRegistryDecodeError::InvalidMetadataLength)
        ));
        bytes = decode_hex(SERVICE_DESK_HEX).unwrap();
        let metadata_length = usize::from(bytes[ENVELOPE_PREFIX_BYTES + 14]);
        let version_marker = ENVELOPE_PREFIX_BYTES + 15 + metadata_length;
        bytes[version_marker] = 0x81;
        assert!(matches!(
            decode_extension_zipped_info(&bytes),
            Err(ExtensionRegistryDecodeError::InvalidVersionEncoding)
        ));
        bytes = decode_hex(SERVICE_DESK_HEX).unwrap();
        let last = bytes.len() - 1;
        bytes[0..4].copy_from_slice(&EXTENSION_INFO_MAGIC_8_3_27);
        bytes[last] = 0xff;
        assert!(matches!(
            decode_extension_zipped_info(&bytes),
            Err(ExtensionRegistryDecodeError::UnsupportedTrailer)
        ));
    }

    #[test]
    fn query_quotes_database_identifier() {
        let preflight = extension_registry_preflight_query("db]name");
        let rows = extension_registry_rows_query("db]name");
        assert!(preflight.contains("FROM [db]]name].dbo._ExtensionsInfo"));
        assert!(rows.contains("FROM [db]]name].dbo._ExtensionsInfo"));
        assert!(!rows.contains("SELECT TOP ("));
        assert!(rows.matches("DATALENGTH(").count() >= 2);
        assert!(rows.contains("varchar(max)"));
        assert!(!rows.contains("FOR JSON"));
    }

    #[test]
    fn registry_query_resolves_the_database_year_offset() {
        let rows = extension_registry_rows_query("db]name");
        assert!(rows.contains("[db]]name].dbo._YearOffset"));
        assert!(rows.contains("COUNT_BIG(*)"));
        assert!(rows.contains("DATEADD(year, -@year_offset, _UpdateTime)"));
        assert!(!rows.contains("DATEADD(year, -2000, _UpdateTime)"));
    }

    #[test]
    fn decodes_1c_binary_reference_as_canonical_uuid() {
        assert_eq!(
            decode_registry_uuid("8780107B44A2858A11E80773347EEA01").unwrap(),
            "347eea01-0773-11e8-8780-107b44a2858a"
        );
    }

    #[test]
    fn transport_preflight_rejects_physical_name_width_and_host_overflow() {
        assert!(
            validate_preflight(RegistryBounds {
                rows: 1,
                max_name_bytes: MAX_EXTENSION_NAME_BYTES + 2,
                max_blob_bytes: 1
            })
            .is_err()
        );
        assert!(
            validate_preflight(RegistryBounds {
                rows: usize::MAX,
                max_name_bytes: 2,
                max_blob_bytes: 1
            })
            .is_err()
        );
        assert!(
            validate_preflight(RegistryBounds {
                rows: 1,
                max_name_bytes: 2,
                max_blob_bytes: usize::MAX
            })
            .is_err()
        );
        assert!(
            validate_preflight(RegistryBounds {
                rows: 1025,
                max_name_bytes: MAX_EXTENSION_NAME_BYTES,
                max_blob_bytes: 4001
            })
            .is_ok()
        );
    }

    fn args(user: Option<&str>, password: Option<&str>) -> MssqlExtensionListArgs {
        MssqlExtensionListArgs {
            sqlcmd: Some(PathBuf::from("sqlcmd")),
            server: "localhost".to_owned(),
            sql_user: user.map(str::to_owned),
            sql_pwd: password.map(str::to_owned),
            sql_pwd_env: "TEST_PASSWORD".to_owned(),
            sqlcmd_trust_cert: false,
            database: "db".to_owned(),
            format: crate::cli::MssqlExtensionListFormat::Json,
        }
    }

    #[test]
    fn sql_password_resolution_covers_inline_environment_integrated_and_missing() {
        assert_eq!(
            resolve_password_with(&args(Some("sa"), Some("inline")), |_| None).unwrap(),
            Some("inline".to_owned())
        );
        assert_eq!(
            resolve_password_with(&args(Some("sa"), None), |_| Some("environment".to_owned()))
                .unwrap(),
            Some("environment".to_owned())
        );
        assert_eq!(
            resolve_password_with(&args(None, None), |_| None).unwrap(),
            None
        );
        let error = resolve_password_with(&args(Some("sa"), None), |_| None).unwrap_err();
        assert!(
            error
                .downcast_ref::<ExtensionRegistryTransportError>()
                .is_some_and(|error| matches!(
                    error,
                    ExtensionRegistryTransportError::MissingSqlPassword { .. }
                ))
        );
    }

    fn snapshot_report() -> MssqlExtensionListReport {
        MssqlExtensionListReport {
            schema_version: 1,
            storage_profile: "mssql-extensions-info-8.3.27",
            database: "Тестовая база".to_owned(),
            extensions: vec![MssqlExtensionInfo {
                physical_registry_id: [0; 16],
                registry_version: [0; 8],
                zipped_info: Vec::new(),
                registry_id: "347eea01-0773-11e8-8780-107b44a2858a".to_owned(),
                name: "Русское расширение с пробелом".to_owned(),
                version: String::new(),
                order: 1,
                active: true,
                purpose: MssqlExtensionPurpose::Customization,
                scope: MssqlExtensionScope::Infobase,
                safe_mode: MssqlExtensionField::Available(false),
                security_profile_name: MssqlExtensionField::Unavailable,
                unsafe_action_protection: MssqlExtensionField::Available(false),
                used_in_distributed_infobase: false,
                update_timestamp: "2026-08-29T10:00:00".to_owned(),
                active_cas_root: "4d6d417ad243f0cb8ecc3969cbd7aa2b429fd1af".to_owned(),
            }],
        }
    }

    #[test]
    fn json_snapshot_is_stable_and_explicit_about_unavailable_fields() {
        let json = serde_json::to_string_pretty(&snapshot_report()).unwrap();
        assert_eq!(
            json,
            include_str!("../tests/fixtures/mssql_extension_list_snapshot.json").trim()
        );
    }

    #[test]
    fn table_snapshot_quotes_names_and_empty_versions_unambiguously() {
        assert_eq!(
            render_extension_table(&snapshot_report()),
            "order=1 active=yes safe=no unsafe=no distributed=no purpose=customization scope=infobase version=\"\" name=\"Русское расширение с пробелом\" cas_root=4d6d417ad243f0cb8ecc3969cbd7aa2b429fd1af updated=2026-08-29T10:00:00 security_profile=unavailable\n"
        );
    }
}
