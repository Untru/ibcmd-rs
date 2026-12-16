//! Closed selection and write policy for native MSSQL storage layouts.
//!
//! This axis is deliberately independent from the XML source dialect: an XML
//! 2.20/2.21 document does not prove which native database layout is safe to
//! mutate.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use clap::ValueEnum;
use ibcmd_core::artifact::ProfileId;
use ibcmd_core::profile::{CapabilityId, CapabilityState, EffectiveProfile};
use ibcmd_core::storage::{EXTENSION_FORMATS_8327_1989, supports_extension_format_8327_2214};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::profile_process::{MAX_PROBE_OUTPUT_BYTES, bounded_output};
use crate::sql::{SqlBackend, SqlExec, SqlLogin, SqlTarget};

/// Capability that admits main-configuration writes for a platform profile.
pub const CAPABILITY_MAIN_WRITE: &str = "mssql.main.write";
/// The own exclusive `config apply` (`mssql-config-apply`): a stage that needs no
/// restructuring moved from `ConfigSave` into `Config` in one transaction.
pub const CAPABILITY_CONFIG_APPLY: &str = "mssql.config.apply";
/// First publication into an explicitly uninitialized database only.
pub const CAPABILITY_CONFIG_APPLY_INITIAL: &str = "mssql.config.apply.initial";
/// Exact-profile publication of a measured retained Catalog transition.
pub const CAPABILITY_CONFIG_APPLY_EXISTING_CATALOG: &str = "mssql.config.apply.existing-catalog";
/// Exact-profile own ordinary-module route, not a generic native-parity gate.
pub const CAPABILITY_CONFIG_APPLY_EXISTING_MODULE_PORTABLE: &str =
    "mssql.config.apply.existing-module.portable";
/// The dynamic (online) `config apply` of the drop-in (`--dynamic=force`): a small delta stage
/// published as a generation while sessions are connected, with the writes the platform's own
/// `force` makes besides (`docs/apply/dropin-dynamic.md`).
pub const CAPABILITY_CONFIG_APPLY_DYNAMIC: &str = "mssql.config.apply.dynamic";
/// Capability that admits extension writes for a platform profile.
pub const CAPABILITY_EXTENSION_WRITE: &str = "mssql.extension.write";
/// Profile fingerprint key for `IBVersion`/`PlatformVersionReq`.
pub const FINGERPRINT_IB_VERSION: &str = "mssql.ibversion";
/// Profile fingerprint key for the canonical five-table schema digest.
pub const FINGERPRINT_CONFIG_SCHEMA: &str = "mssql.config-schema.sha256";

/// Native platform layouts that may be selected by MSSQL commands.
///
/// The enum keeps the command line closed; what each build may do is declared
/// by its bundled profile in `profiles/platform`, never by a match arm here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ValueEnum)]
pub enum MssqlNativePlatformProfile {
    #[value(name = "platform-8.3.27.1989")]
    Platform8_3_27_1989,
    #[value(name = "platform-8.3.27.2214")]
    Platform8_3_27_2214,
    #[value(name = "platform-8.3.27.2342")]
    Platform8_3_27_2342,
    #[value(name = "platform-8.5.1.1150")]
    Platform8_5_1_1150,
    #[value(name = "platform-8.5.1.1529")]
    Platform8_5_1_1529,
}

impl MssqlNativePlatformProfile {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Platform8_3_27_1989 => "platform-8.3.27.1989",
            Self::Platform8_3_27_2214 => "platform-8.3.27.2214",
            Self::Platform8_3_27_2342 => "platform-8.3.27.2342",
            Self::Platform8_5_1_1150 => "platform-8.5.1.1150",
            Self::Platform8_5_1_1529 => "platform-8.5.1.1529",
        }
    }

    /// Resolves the bundled declaration that owns this build's policy.
    pub fn effective_profile(self) -> Result<EffectiveProfile> {
        let registry = ibcmd_compiler_families::profile_registry::load_bundled_profile_registry()?;
        let id = ProfileId::parse(self.id())
            .map_err(|error| anyhow!("invalid platform profile id `{}`: {error}", self.id()))?;
        registry
            .get(&id)
            .cloned()
            .ok_or_else(|| anyhow!("platform profile `{}` is not bundled", self.id()))
    }

    /// Admits an operation only when the profile declares the capability as
    /// `supported`. An undeclared capability fails closed exactly like an
    /// explicit `unsupported` declaration.
    fn require_capability(self, capability: &str) -> Result<()> {
        let profile = self.effective_profile()?;
        let id = CapabilityId::parse(capability)
            .map_err(|error| anyhow!("invalid capability id `{capability}`: {error}"))?;
        match profile.capabilities.get(&id).map(|entry| entry.value) {
            Some(CapabilityState::Supported) => Ok(()),
            Some(CapabilityState::Unsupported) => bail!(
                "capability `{capability}` is explicitly unsupported for platform profile `{}`",
                self.id()
            ),
            None => bail!(
                "capability `{capability}` is not declared for platform profile `{}`; declare it in profiles/platform/ only with native evidence",
                self.id()
            ),
        }
    }

    /// Main writes require an evidenced activation protocol for the build.
    pub fn require_main_write_supported(self) -> Result<()> {
        self.require_capability(CAPABILITY_MAIN_WRITE)
    }

    pub fn require_online_configuration_module_source_supported(self) -> Result<()> {
        self.require_capability("mssql.main.online.configuration-module-source")
    }

    /// Admits promotion of an already staged ordinary main configuration
    /// through a freshly created managed worker lifetime.
    pub fn require_managed_staged_main_worker_supported(self) -> Result<()> {
        if self == Self::Platform8_3_27_2214 {
            return self.require_main_write_supported();
        }
        self.require_capability("mssql.main.worker.staged-activation")
    }

    pub fn require_live_checkpoint_supported(self) -> Result<()> {
        match self {
            Self::Platform8_3_27_2214 => self.require_main_write_supported(),
            _ => self.require_capability("mssql.live.checkpoint"),
        }
    }

    /// The own exclusive apply requires that its end state was compared with
    /// the native apply on this build.
    pub fn require_config_apply_supported(self) -> Result<()> {
        self.require_capability(CAPABILITY_CONFIG_APPLY)
    }

    /// An initial-only capability cannot authorize existing-generation writes.
    pub fn require_initial_config_apply_supported(self) -> Result<()> {
        self.require_config_apply_supported()
            .or_else(|_| self.require_capability(CAPABILITY_CONFIG_APPLY_INITIAL))
    }

    /// Exclusive reimport of the three configuration service rows only.
    /// The caller must verify the staged content against the active snapshot.
    pub fn require_service_refresh_supported(self) -> Result<()> {
        self.require_capability("mssql.config.apply.service-refresh")
    }

    pub fn require_existing_catalog_apply_supported(self) -> Result<()> {
        self.require_capability(CAPABILITY_CONFIG_APPLY_EXISTING_CATALOG)
    }

    /// The shared, complete portable module planner has a separate functional
    /// admission. It never grants native-equivalent general or dynamic apply.
    pub fn require_portable_existing_module_supported(self) -> Result<()> {
        self.require_capability(CAPABILITY_CONFIG_APPLY_EXISTING_MODULE_PORTABLE)
    }

    /// The dynamic apply requires that its generation, its change registrations and
    /// `MobileVersions.dat` were compared with the native `--dynamic=force` on this build.
    /// 8.5.1.1150 admission is additionally restricted by the dynamic planner to
    /// its measured initial five-row CommonModule or module-only CommonForm cohort.
    pub fn require_config_apply_dynamic_supported(self) -> Result<()> {
        self.require_capability(CAPABILITY_CONFIG_APPLY_DYNAMIC)
    }

    /// Native 8.5.1.1150 re-stamps only the final block of its signed `root`
    /// payload even on a body-only import. This does not admit another root,
    /// unsigned/signed conversion, or a different payload layout. Callers must
    /// still bind both complete physical rows and judge the staged metadata.
    pub fn accepts_dynamic_root_restamp(self, stored: &[u8], staged: &[u8]) -> bool {
        if self != Self::Platform8_5_1_1150 {
            return false;
        }
        fn parts(bytes: &[u8]) -> Option<(Uuid, Vec<u8>)> {
            // Bound the complete inflated row before parsing; measured native
            // rows are 222 bytes and have no whitespace outside the braces.
            if bytes.len() > 300 {
                return None;
            }
            let text =
                std::str::from_utf8(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()?;
            let inner = text.strip_prefix('{')?.strip_suffix('}')?;
            let mut fields = inner.splitn(3, ',');
            if fields.next()? != "2" {
                return None;
            }
            let identity = fields.next()?;
            let uuid = Uuid::parse_str(identity).ok()?;
            if uuid.hyphenated().to_string() != identity {
                return None;
            }
            let encoded = fields.next()?;
            // Bound before decoding: the measured 128-byte payload is 172
            // base64 characters; native CR/LF wrapping is the only extra data.
            if encoded.len() > 256
                || encoded.chars().any(|c| {
                    !(c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '\r' | '\n'))
                })
            {
                return None;
            }
            let payload = ibcmd_1c_text::decode_base64_mime_lenient(encoded)?;
            let canonical: String = encoded
                .chars()
                .filter(|c| !matches!(c, '\r' | '\n'))
                .collect();
            (payload.len() == 128 && ibcmd_1c_text::encode_base64(&payload) == canonical)
                .then_some((uuid, payload))
        }
        match (parts(stored), parts(staged)) {
            (Some((old_id, old)), Some((new_id, new))) => {
                old_id == new_id && old[..112] == new[..112]
            }
            _ => false,
        }
    }

    /// XML dialect does not authorize a different CAS storage format.
    #[doc(hidden)]
    pub fn require_extension_storage_format(self, format: u32) -> Result<()> {
        let admitted = match self {
            Self::Platform8_5_1_1150 => [80_327, 80_501].contains(&format),
            Self::Platform8_5_1_1529 => false,
            Self::Platform8_3_27_2342 => format == 80_327,
            Self::Platform8_3_27_1989 => EXTENSION_FORMATS_8327_1989.contains(&format),
            Self::Platform8_3_27_2214 => supports_extension_format_8327_2214(format),
        };
        if admitted {
            Ok(())
        } else {
            bail!(
                "extension storage format {format} is not evidenced for {}",
                self.id()
            )
        }
    }

    /// Native publication on 1529 evidences the active CAS image, not our writer.
    pub fn require_extension_preview_supported(self) -> Result<()> {
        match self {
            Self::Platform8_5_1_1529 => self.require_capability("mssql.extension.preview"),
            _ => self.require_extension_write_supported(),
        }
    }

    pub fn require_extension_preview_storage_format(self, format: u32) -> Result<()> {
        match (self, format) {
            (Self::Platform8_5_1_1529, 80_324 | 80_501) => Ok(()),
            _ => self.require_extension_storage_format(format),
        }
    }

    /// Extension mutation requires an evidenced CAS/registry protocol.
    pub fn require_extension_write_supported(self) -> Result<()> {
        self.require_capability(CAPABILITY_EXTENSION_WRITE)
    }
}

/// Independently observed SQL storage and RAS build/registration evidence.
/// Only the managed exact-registration path proves their physical binding.
#[derive(Debug, Clone)]
pub struct MssqlNativeProfileVerification {
    pub claimed_platform_profile: String,
    pub verified_platform_profile: String,
    pub storage_schema_sha256: String,
    pub ib_version: i32,
    pub platform_version_req: i32,
    pub verified_cluster_id: Uuid,
    pub verified_infobase_id: Uuid,
    pub identity_source: &'static str,
    /// Summary registration does not expose its physical SQL server/database.
    pub physical_database_binding_verified: bool,
}

pub struct MssqlNativeProfileVerificationOptions<'a> {
    /// sqlcmd.exe for the schema probe (`--sqlcmd`); the built-in SQL client
    /// otherwise.
    pub sqlcmd: Option<&'a Path>,
    pub rac: &'a Path,
    pub ras_endpoint: &'a str,
    pub server: &'a str,
    pub database: &'a str,
    pub cluster_id: Option<Uuid>,
    pub infobase_id: Option<Uuid>,
    /// Legacy direct-route option; ignored unless used by an owned managed operation.
    pub infobase_user: Option<&'a str>,
    pub infobase_pwd: Option<&'a str>,
    pub sql_user: Option<&'a str>,
    pub sql_pwd: Option<&'a str>,
    pub sql_pwd_env: &'a str,
    pub sqlcmd_trust_cert: bool,
}

#[derive(Debug)]
struct NativeStorageProbe {
    ib_version: i32,
    platform_version_req: i32,
    columns: Vec<String>,
}

#[derive(Debug)]
struct RasDatabaseBinding {
    cluster_id: Uuid,
    infobase_id: Uuid,
    evidence: RasIdentityEvidence,
}

#[derive(Debug, Clone, Copy)]
enum RasIdentityEvidence {
    ClusterSummary,
    PhysicalDatabaseRegistration,
}

impl RasIdentityEvidence {
    fn source(self) -> &'static str {
        match self {
            Self::ClusterSummary => {
                "rac_agent_exact_build_plus_cluster_summary_plus_independent_live_sql_schema"
            }
            Self::PhysicalDatabaseRegistration => {
                "rac_agent_exact_build_plus_registered_infobase_plus_live_sql_schema"
            }
        }
    }
}

/// Verify both the live native schema and the exact RAS agent build. SQL
/// storage alone does not expose the exact 1C executable build, and the five
/// configuration tables have the same seven-column shape on the observed 8.3
/// and 8.5 databases. Consequently a CLI enum alone never establishes build
/// identity.
pub fn verify_mssql_native_profile(
    claimed: MssqlNativePlatformProfile,
    options: MssqlNativeProfileVerificationOptions<'_>,
) -> Result<MssqlNativeProfileVerification> {
    verify_direct_mssql_native_profile(claimed, options)
}

/// Reads the authenticated registration for a narrowly admitted source write.
/// The ordinary summary remains sufficient only for callers that do not need
/// to prove the registration's physical SQL target.
pub fn verify_mssql_native_profile_for_configuration_module_source(
    claimed: MssqlNativePlatformProfile,
    options: MssqlNativeProfileVerificationOptions<'_>,
) -> Result<MssqlNativeProfileVerification> {
    options
        .infobase_user
        .filter(|value| !value.is_empty())
        .context("configuration module publication requires --infobase-user")?;
    options
        .infobase_pwd
        .filter(|value| !value.is_empty())
        .context("configuration module publication requires --infobase-pwd")?;
    verify_local_physical_registration(claimed, options)
}

/// Exact 2342 extension writes need the physical SQL target from the local registration.
pub fn verify_mssql_native_profile_for_extension_write(
    claimed: MssqlNativePlatformProfile,
    options: MssqlNativeProfileVerificationOptions<'_>,
) -> Result<MssqlNativeProfileVerification> {
    if claimed == MssqlNativePlatformProfile::Platform8_3_27_2342 {
        verify_local_physical_registration(claimed, options)
    } else {
        verify_mssql_native_profile(claimed, options)
    }
}

fn verify_local_physical_registration(
    claimed: MssqlNativePlatformProfile,
    options: MssqlNativeProfileVerificationOptions<'_>,
) -> Result<MssqlNativeProfileVerification> {
    let local_port = options
        .ras_endpoint
        .rsplit_once(':')
        .filter(|(host, _)| matches!(*host, "localhost" | "127.0.0.1" | "[::1]"))
        .and_then(|(_, port)| port.parse::<u16>().ok())
        .filter(|port| *port != 0)
        .context("physical registration verification requires a local RAS endpoint")?;
    let cluster_id = options.cluster_id.context("missing --cluster-id")?;
    let infobase_id = options.infobase_id.context("missing --infobase-id")?;
    let mut registration_args = vec![
        "infobase".to_owned(),
        "info".to_owned(),
        format!("--cluster={cluster_id}"),
        format!("--infobase={infobase_id}"),
    ];
    match (options.infobase_user, options.infobase_pwd) {
        (None, None) => {}
        (Some(user), Some(password)) if !user.is_empty() && !password.is_empty() => {
            registration_args.extend([
                format!("--infobase-user={user}"),
                format!("--infobase-pwd={password}"),
            ]);
        }
        _ => bail!("supply both --infobase-user and --infobase-pwd for physical registration"),
    }
    registration_args.push(options.ras_endpoint.to_owned());
    let verified = (|| -> Result<_> {
        let rac = resolve_local_configuration_source_rac(options.rac)?;
        let local = read_local_configuration_source_ras(&rac, local_port)?;
        let build = read_rac_agent_build(&rac, options.ras_endpoint)?;
        let servers = run_rac_bounded(
            &rac,
            [
                "server".to_owned(),
                "list".to_owned(),
                format!("--cluster={cluster_id}"),
                options.ras_endpoint.to_owned(),
            ],
        )?;
        let servers = parse_rac_blocks(&servers);
        let [server] = servers.as_slice() else {
            bail!("physical registration verification requires a single local cluster server");
        };
        if !server
            .get("agent-host")
            .is_some_and(|host| host.eq_ignore_ascii_case(&local.hostname))
            || server.get("agent-port").and_then(|p| p.parse::<u16>().ok())
                != Some(local.agent_port)
        {
            bail!("physical registration verification found a different cluster agent");
        }
        let registration = run_rac_bounded(&rac, registration_args)?;
        require_infobase_summary(&registration, infobase_id)?;
        let records = parse_rac_blocks(&registration);
        let [record] = records.as_slice() else {
            bail!("expected one physical infobase registration");
        };
        require_registered_database(
            &records,
            &infobase_id.to_string(),
            options.server,
            options.database,
        )?;
        if record.get("db-server").map(String::as_str) != Some(options.server)
            || record.get("db-name").map(String::as_str) != Some(options.database)
        {
            bail!("infobase registration does not name the exact physical SQL target");
        }
        if read_local_configuration_source_ras(&rac, local_port)? != local {
            bail!("the local RAS registration changed during verification");
        }
        verify_probe(
            claimed,
            &build,
            parse_probe(&run_probe(&options)?)?,
            RasDatabaseBinding {
                cluster_id,
                infobase_id,
                evidence: RasIdentityEvidence::PhysicalDatabaseRegistration,
            },
        )
    })();
    verified.map_err(|error| {
        anyhow!(
            "{}",
            redact_managed_secrets(
                &format!("{error:#}"),
                &[
                    options.infobase_user.unwrap_or_default(),
                    options.infobase_pwd.unwrap_or_default(),
                    options.sql_pwd.unwrap_or_default(),
                ]
            )
        )
    })
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct LocalConfigurationSourceRas {
    hostname: String,
    agent_port: u16,
    ras_pid: u32,
    ras_birth: u64,
    agent_pid: u32,
    agent_birth: u64,
    ras_path: std::path::PathBuf,
    agent_path: std::path::PathBuf,
}

#[cfg(not(windows))]
fn resolve_local_configuration_source_rac(_: &Path) -> Result<std::path::PathBuf> {
    bail!("configuration module source publication requires local Windows RAS and ragent")
}

#[cfg(windows)]
fn resolve_local_configuration_source_rac(rac: &Path) -> Result<std::path::PathBuf> {
    let candidate = if rac.extension().is_none() {
        rac.with_extension("exe")
    } else {
        rac.to_owned()
    };
    let resolved = if candidate.file_name() == Some(candidate.as_os_str()) {
        let exe = std::env::current_exe()?;
        let windows = std::env::var_os("SystemRoot").map(std::path::PathBuf::from);
        let path = std::env::var_os("PATH").unwrap_or_default();
        exe.parent()
            .map(Path::to_owned)
            .into_iter()
            .chain(windows.iter().map(|directory| directory.join("System32")))
            .chain(windows.iter().cloned())
            .chain(
                std::env::split_paths(&path).filter(|directory| !directory.as_os_str().is_empty()),
            )
            .map(|directory| directory.join(&candidate))
            .find(|path| path.is_file())
            .context("local native RAC path is unavailable")?
    } else {
        candidate
    };
    anyhow::ensure!(resolved.is_file(), "local native RAC path is unavailable");
    resolved
        .canonicalize()
        .context("local native RAC path is unavailable")
}

#[cfg(not(windows))]
fn read_local_configuration_source_ras(_: &Path, _: u16) -> Result<LocalConfigurationSourceRas> {
    bail!("configuration module source publication requires local Windows RAS and ragent")
}

#[cfg(windows)]
fn read_local_configuration_source_ras(
    rac: &Path,
    ras_port: u16,
) -> Result<LocalConfigurationSourceRas> {
    let script = format!(
        r#"$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
function Listener([uint16]$port,[string]$name) {{
    $owners=@(Get-NetTCPConnection -State Listen -LocalPort $port |
        Where-Object LocalAddress -in '127.0.0.1','0.0.0.0','::1','::' |
        Select-Object -ExpandProperty OwningProcess -Unique)
    if($owners.Count -ne 1){{throw 'Expected one private native listener'}}
    $process=Get-CimInstance Win32_Process -Filter ('ProcessId='+[uint32]$owners[0])
    if($process.Name -ine $name -or !$process.ExecutablePath -or !$process.CreationDate){{
        throw 'Unexpected native listener owner'
    }}
    return $process
}}
$ras=Listener {ras_port} 'ras.exe'
if($ras.CommandLine -notmatch '^\s*(?:"[^"]*ras\.exe"|[^\s]+)\s+cluster\s+--port={ras_port}\s+(?:localhost|127\.0\.0\.1|\[::1\]):(?<port>[0-9]+)\s*$'){{
    throw 'RAS is not serving an explicitly local native agent'
}}
$agentPort=[uint16]$Matches['port']
$agent=Listener $agentPort 'ragent.exe'
@{{
    hostname=$env:COMPUTERNAME; agent_port=$agentPort;
    ras_pid=[uint32]$ras.ProcessId; ras_birth=$ras.CreationDate.ToFileTimeUtc();
    agent_pid=[uint32]$agent.ProcessId; agent_birth=$agent.CreationDate.ToFileTimeUtc();
    ras_path=$ras.ExecutablePath; agent_path=$agent.ExecutablePath
}} | ConvertTo-Json -Compress"#
    );
    let windows =
        std::env::var_os("SystemRoot").context("Windows system directory is unavailable")?;
    let mut command =
        Command::new(Path::new(&windows).join("System32/WindowsPowerShell/v1.0/powershell.exe"));
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    let output =
        bounded_output(&mut command).context("could not inspect the local RAS listeners")?;
    if !output.status.success() {
        bail!("physical registration verification requires a local RAS and ragent");
    }
    let local: LocalConfigurationSourceRas =
        serde_json::from_str(&output.stdout).context("invalid local native RAS observation")?;
    let directory = rac
        .parent()
        .context("local native RAC directory is unavailable")?;
    for (observed, expected) in [
        (&local.ras_path, "ras.exe"),
        (&local.agent_path, "ragent.exe"),
    ] {
        if observed.canonicalize()? != directory.join(expected).canonicalize()? {
            bail!("physical registration verification requires RAS and ragent from the RAC build");
        }
    }
    Ok(local)
}

/// Internal credentials created by the owned creator. This is neither a
/// serialized ownership proof nor a public endpoint-adoption switch.
pub(crate) struct ManagedRacReadAuth<'a> {
    pub agent_user: &'a str,
    pub agent_password: &'a str,
    pub cluster_user: &'a str,
    pub cluster_password: &'a str,
}

fn redact_managed_secrets(value: &str, secrets: &[&str]) -> String {
    let mut secrets: Vec<_> = secrets
        .iter()
        .copied()
        .filter(|secret| !secret.is_empty())
        .collect();
    // A shorter password may be a prefix of another credential.
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    secrets
        .into_iter()
        .fold(value.to_owned(), |message, secret| {
            message.replace(secret, "[redacted]")
        })
}

pub(crate) enum ManagedRegistrationEvidence<'a> {
    Rac(&'a str),
    #[cfg(windows)]
    WorkingProcess(&'a ManagedPhysicalRegistration),
}

#[cfg(windows)]
const MANAGED_RAC_MSSQL_DBMS: &str = "MSSQLServer";

#[cfg(windows)]
pub(crate) struct ManagedPhysicalRegistration {
    pub name: String,
    pub dbms: String,
    pub server: String,
    pub database: String,
    pub scheduled_jobs_denied: bool,
}

#[cfg(windows)]
impl ManagedPhysicalRegistration {
    pub(crate) fn require_target(&self, server: &str, database: &str) -> Result<()> {
        if !self.scheduled_jobs_denied
            || self.name != database
            || self.dbms != MANAGED_RAC_MSSQL_DBMS
            || self.database != database
            || normalized_sql_server(&self.server) != normalized_sql_server(server)
        {
            bail!("owned worker did not report the exact physical MSSQL infobase mapping");
        }
        Ok(())
    }
}

#[cfg(all(test, windows))]
#[test]
fn managed_worker_physical_mapping_requires_all_authenticated_fields() {
    let mut registration = ManagedPhysicalRegistration {
        name: "ManagedIB".into(),
        dbms: "MSSQLServer".into(),
        server: "tcp:127.0.0.1,14409".into(),
        database: "managedib".into(),
        scheduled_jobs_denied: true,
    };
    assert!(
        registration
            .require_target("127.0.0.1,14409", "ManagedIB")
            .is_err()
    );
    registration.database = "ManagedIB".into();
    assert!(
        registration
            .require_target("127.0.0.1,14409", "ManagedIB")
            .is_ok()
    );
    assert!(
        registration
            .require_target("127.0.0.1,14408", "ManagedIB")
            .is_err()
    );
    registration.scheduled_jobs_denied = false;
    assert!(
        registration
            .require_target("127.0.0.1,14409", "ManagedIB")
            .is_err()
    );
    registration.scheduled_jobs_denied = true;
    registration.database.clear();
    assert!(
        registration
            .require_target("127.0.0.1,14409", "ManagedIB")
            .is_err()
    );
}

pub(crate) fn verify_mssql_native_profile_managed_observation(
    claimed: MssqlNativePlatformProfile,
    options: MssqlNativeProfileVerificationOptions<'_>,
    authentication: &ManagedRacReadAuth<'_>,
    agent_version: &str,
    registration: ManagedRegistrationEvidence<'_>,
) -> Result<MssqlNativeProfileVerification> {
    // Authenticated native diagnostics can echo both internal account names
    // and passwords. These remain owned-worker credentials, never required
    // from a direct SQL caller.
    let secrets = [
        authentication.agent_user,
        authentication.agent_password,
        authentication.cluster_user,
        authentication.cluster_password,
        options.infobase_pwd.unwrap_or_default(),
        options.sql_pwd.unwrap_or_default(),
    ];
    let result = (|| -> Result<_> {
        if options.sqlcmd.is_some() {
            bail!("managed profile requires the built-in SQL client");
        }
        let cluster_id = options
            .cluster_id
            .context("managed profile cluster UUID absent")?;
        let infobase_id = options
            .infobase_id
            .context("managed profile infobase UUID absent")?;
        match registration {
            ManagedRegistrationEvidence::Rac(raw) => require_registered_database(
                &parse_rac_blocks(raw),
                &infobase_id.to_string(),
                options.server,
                options.database,
            )?,
            #[cfg(windows)]
            ManagedRegistrationEvidence::WorkingProcess(receipt) => {
                receipt.require_target(options.server, options.database)?;
            }
        }
        let build = parse_rac_agent_build(agent_version)?;
        let probe = parse_probe(&run_probe(&options)?)?;
        verify_probe(
            claimed,
            &build,
            probe,
            RasDatabaseBinding {
                cluster_id,
                infobase_id,
                evidence: RasIdentityEvidence::PhysicalDatabaseRegistration,
            },
        )
    })();
    result
        // Native failure text can echo argv. Redact the complete error chain.
        .map_err(|error| {
            anyhow!(
                "{}",
                redact_managed_secrets(&format!("{error:#}"), &secrets)
            )
        })
}

#[cfg(test)]
mod managed_auth_tests {
    use super::*;

    #[test]
    fn exact_2342_admits_only_the_measured_extension_storage() -> Result<()> {
        let profile = MssqlNativePlatformProfile::Platform8_3_27_2342;
        let declaration = profile.effective_profile()?;
        require_declared_fingerprint(&declaration, FINGERPRINT_IB_VERSION, "7|80313")?;
        assert!(require_declared_fingerprint(&declaration, FINGERPRINT_IB_VERSION, "7|0").is_err());
        assert!(profile.require_main_write_supported().is_err());
        profile.require_extension_write_supported()?;
        profile.require_extension_storage_format(80_327)?;
        assert!(profile.require_extension_storage_format(80_324).is_err());
        assert!(profile.require_extension_storage_format(80_501).is_err());
        Ok(())
    }

    #[test]
    fn compatibility_80322_is_supported_for_existing_2214_extensions() {
        let profile = MssqlNativePlatformProfile::Platform8_3_27_2214;
        profile
            .require_extension_preview_storage_format(80_322)
            .unwrap();
        profile.require_extension_storage_format(80_322).unwrap();
        for other in [
            MssqlNativePlatformProfile::Platform8_3_27_1989,
            MssqlNativePlatformProfile::Platform8_3_27_2342,
            MssqlNativePlatformProfile::Platform8_5_1_1150,
            MssqlNativePlatformProfile::Platform8_5_1_1529,
        ] {
            assert!(
                other
                    .require_extension_preview_storage_format(80_322)
                    .is_err()
            );
            assert!(other.require_extension_storage_format(80_322).is_err());
        }
    }

    #[test]
    fn review_579_extension_formats_are_bound_to_the_exact_profile() {
        let v85 = MssqlNativePlatformProfile::Platform8_5_1_1150;
        let v27 = MssqlNativePlatformProfile::Platform8_3_27_2214;
        for format in [80_310, 80_314, 80_321, 80_324] {
            assert!(
                v85.require_extension_storage_format(format).is_err(),
                "{format}"
            );
            assert!(
                v27.require_extension_storage_format(format).is_ok(),
                "{format}"
            );
        }
        assert!(v85.require_extension_storage_format(80_327).is_ok());
        assert!(v85.require_extension_storage_format(80_501).is_ok());
        assert!(v27.require_extension_storage_format(80_327).is_ok());
        assert!(v27.require_extension_storage_format(80_501).is_err());
        for profile in [v85, v27] {
            assert!(profile.require_extension_storage_format(80_328).is_err());
        }
    }

    #[test]
    fn exact_851150_extension_write_is_admitted() {
        MssqlNativePlatformProfile::Platform8_5_1_1150
            .require_extension_write_supported()
            .expect("measured extension stage and activation must be admitted on exact 8.5.1.1150");
    }

    #[test]
    fn managed_auth_redacts_all_credentials() {
        assert_eq!(
            redact_managed_secrets(
                "abc/abcdef/IBpassword/SQLpassword",
                &["abc", "abcdef", "IBpassword", "SQLpassword", ""]
            ),
            "[redacted]/[redacted]/[redacted]/[redacted]"
        );
    }
}

fn verify_direct_mssql_native_profile(
    claimed: MssqlNativePlatformProfile,
    options: MssqlNativeProfileVerificationOptions<'_>,
) -> Result<MssqlNativeProfileVerification> {
    verify_direct_mssql_native_profile_with_probe(claimed, options, run_probe)
}

fn verify_direct_mssql_native_profile_with_probe(
    claimed: MssqlNativePlatformProfile,
    options: MssqlNativeProfileVerificationOptions<'_>,
    probe: impl FnOnce(&MssqlNativeProfileVerificationOptions<'_>) -> Result<String>,
) -> Result<MssqlNativeProfileVerification> {
    let agent_build = read_rac_agent_build(options.rac, options.ras_endpoint)?;
    let binding = verify_ras_infobase_summary(
        options.rac,
        options.ras_endpoint,
        options.cluster_id,
        options.infobase_id,
    )?;
    let output = probe(&options)?;
    verify_probe(claimed, &agent_build, parse_probe(&output)?, binding)
}

fn read_rac_agent_build(rac: &Path, ras_endpoint: &str) -> Result<String> {
    let mut command = Command::new(rac);
    command.arg("agent").arg("version").arg(ras_endpoint);
    let output = bounded_output(&mut command)
        .with_context(|| format!("failed to launch rac at {}", rac.display()))?;
    if !output.status.success() {
        bail!(
            "rac agent version failed: stdout={} stderr={}",
            output.stdout,
            output.stderr
        );
    }
    parse_rac_agent_build(&output.stdout)
}

pub(crate) fn parse_rac_agent_build(output: &str) -> Result<String> {
    let builds = output
        .split(|character: char| !(character.is_ascii_digit() || character == '.'))
        .filter(|token| {
            token.split('.').count() == 4
                && token
                    .split('.')
                    .all(|component| !component.is_empty() && component.parse::<u32>().is_ok())
        })
        .collect::<BTreeSet<_>>();
    if builds.len() != 1 {
        bail!("rac agent version did not return exactly one four-part platform build");
    }
    Ok((*builds.first().expect("one build was checked")).to_owned())
}

fn verify_ras_infobase_summary(
    rac: &Path,
    ras_endpoint: &str,
    cluster_id: Option<Uuid>,
    infobase_id: Option<Uuid>,
) -> Result<RasDatabaseBinding> {
    let cluster_id = cluster_id.ok_or_else(|| {
        anyhow!("native MSSQL verification requires --cluster-id for the RAS registration check")
    })?;
    let infobase_id = infobase_id.ok_or_else(|| {
        anyhow!("native MSSQL verification requires --infobase-id for the RAS registration check")
    })?;
    let registration = run_rac_bounded(
        rac,
        [
            "infobase".to_owned(),
            "summary".to_owned(),
            "info".to_owned(),
            format!("--cluster={cluster_id}"),
            format!("--infobase={infobase_id}"),
            ras_endpoint.to_owned(),
        ],
    )?;
    require_infobase_summary(&registration, infobase_id)?;
    Ok(RasDatabaseBinding {
        cluster_id,
        infobase_id,
        evidence: RasIdentityEvidence::ClusterSummary,
    })
}

/// `summary info` proves one logical registration, never its physical DB mapping.
/// Reject duplicate fields/records and malformed replies rather than hiding them
/// in the permissive parser used for other RAC inventories.
pub(crate) fn require_infobase_summary(text: &str, infobase_id: Uuid) -> Result<()> {
    let mut values = BTreeMap::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (key, value) = line
            .split_once(':')
            .context("unrecognized RAS infobase summary output")?;
        if values
            .insert(key.trim(), value.trim().trim_matches('"'))
            .is_some()
        {
            bail!("ambiguous RAS infobase summary");
        }
    }
    let observed = values
        .get("infobase")
        .and_then(|value| Uuid::parse_str(value).ok());
    if observed != Some(infobase_id) || values.get("name").is_none_or(|v| v.is_empty()) {
        bail!(
            "RAS summary must contain exactly the requested infobase registration `{infobase_id}` and its name"
        );
    }
    Ok(())
}

/// A worker process of the cluster that holds an infobase only for the RAS
/// service's own connections: where the SQL sessions of the tool's own RAS
/// verification live ([`read_infobase_clients`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OwnRasProcess {
    /// The machine the process runs on (`host_name` of its SQL sessions).
    pub host: String,
    /// Its operating-system process id (`host_process_id` of its SQL sessions).
    pub pid: u32,
}

/// What the cluster says about who is connected to one infobase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasInfobaseClients {
    /// Connections and sessions of the infobase that are not the RAS service's
    /// own: a client, a background job, a web or COM connection, ...
    pub clients: Vec<String>,
    /// The worker processes that carry a RAS connection of the infobase and no
    /// other connection or session of it.
    pub ras_only_processes: BTreeSet<OwnRasProcess>,
}

/// Asks the cluster who is connected to the infobase: `rac connection list`,
/// `rac session list` and `rac process list`, without the infobase login (which
/// would itself open a RAS connection).
///
/// Earlier authenticated verification (`rac infobase info --infobase-user`) made
/// the worker process load the infobase, and the process keeps two idle
/// `1CV83 Server` SQL sessions on the database for as long as its RAS
/// connection lives (#409 F-3: observed for 56 minutes after the command
/// ended). They are not users, but the SQL gate of an exclusive activation
/// counts every session. Direct profile verification now uses cluster summary
/// and does not create an infobase login.
pub fn read_infobase_clients(
    rac: &Path,
    ras_endpoint: &str,
    cluster_id: Uuid,
    infobase_id: Uuid,
) -> Result<RasInfobaseClients> {
    let list = |what: &str, extra: Vec<String>| -> Result<Vec<BTreeMap<String, String>>> {
        let mut args = vec![what.to_owned(), "list".to_owned()];
        args.push(format!("--cluster={cluster_id}"));
        args.extend(extra);
        args.push(ras_endpoint.to_owned());
        run_rac_bounded(rac, args)
            .map(|output| parse_rac_blocks(&output))
            .with_context(|| format!("rac {what} list failed"))
    };
    let infobase = format!("--infobase={infobase_id}");
    let connections = list("connection", vec![infobase.clone()])?;
    let sessions = list("session", vec![infobase])?;
    let processes = list("process", Vec::new())?;
    Ok(infobase_clients(&connections, &sessions, &processes))
}

fn infobase_clients(
    connections: &[BTreeMap<String, String>],
    sessions: &[BTreeMap<String, String>],
    processes: &[BTreeMap<String, String>],
) -> RasInfobaseClients {
    let field = |block: &BTreeMap<String, String>, key: &str| -> String {
        block.get(key).cloned().unwrap_or_default()
    };
    let mut clients = Vec::new();
    let mut ras_processes = BTreeSet::new();
    let mut client_processes = BTreeSet::new();
    for connection in connections {
        let process = field(connection, "process");
        let application = field(connection, "application");
        // An application the cluster does not name is not RAS: it counts.
        if application.eq_ignore_ascii_case("RAS") {
            ras_processes.insert(process);
        } else {
            client_processes.insert(process);
            clients.push(format!(
                "connection {} of application {application:?} on {}",
                field(connection, "conn-id"),
                field(connection, "host")
            ));
        }
    }
    for session in sessions {
        client_processes.insert(field(session, "process"));
        clients.push(format!(
            "session {} of user {:?} ({})",
            field(session, "session-id"),
            field(session, "user-name"),
            field(session, "app-id")
        ));
    }
    let ras_only_processes = processes
        .iter()
        .filter_map(|process| {
            let id = field(process, "process");
            if !ras_processes.contains(&id) || client_processes.contains(&id) {
                return None;
            }
            Some(OwnRasProcess {
                host: field(process, "host"),
                pid: field(process, "pid").parse().ok()?,
            })
        })
        .collect();
    RasInfobaseClients {
        clients,
        ras_only_processes,
    }
}

/// An unbound logical registration cannot justify target SQL PID exemptions.
/// Client inventory still refuses before writing; all actual SQL sessions count.
pub fn own_ras_processes_for_exclusive(
    rac: &Path,
    ras_endpoint: &str,
    cluster_id: Uuid,
    infobase_id: Uuid,
) -> Result<Vec<OwnRasProcess>> {
    exclusive_ras_processes(rac, ras_endpoint, cluster_id, infobase_id, false)
}

/// Only an exact physical database-registration observation can establish that
/// the RAS workers belong to the selected SQL target. Summary never can.
pub fn own_ras_processes_for_verified_exclusive(
    rac: &Path,
    ras_endpoint: &str,
    verification: &MssqlNativeProfileVerification,
) -> Result<Vec<OwnRasProcess>> {
    exclusive_ras_processes(
        rac,
        ras_endpoint,
        verification.verified_cluster_id,
        verification.verified_infobase_id,
        verification.physical_database_binding_verified,
    )
}

fn exclusive_ras_processes(
    rac: &Path,
    ras_endpoint: &str,
    cluster_id: Uuid,
    infobase_id: Uuid,
    physical_database_binding_verified: bool,
) -> Result<Vec<OwnRasProcess>> {
    let found = read_infobase_clients(rac, ras_endpoint, cluster_id, infobase_id)?;
    if !found.clients.is_empty() {
        bail!(
            "exclusive activation refused before any write: the cluster reports {} client connection(s) or session(s) on the infobase ({}); end them, or activate `online`",
            found.clients.len(),
            found
                .clients
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    Ok(if physical_database_binding_verified {
        found.ras_only_processes.into_iter().collect()
    } else {
        Vec::new()
    })
}

/// Server-wide DMV visibility is necessary before an empty session result
/// can prove absence. SQL2012+ exposes the columns these queries use; newer
/// numeric majors follow Microsoft's SQL2022-and-later permission rule.
/// CASE always returns 0/1, including NULL version/role/permission results.
/// Source: Microsoft sys.dm_exec_sessions and HAS_PERMS_BY_NAME documentation.
#[doc(hidden)]
pub const SESSION_VISIBILITY_PREDICATE: &str = r#"CASE WHEN TRY_CONVERT(int, SERVERPROPERTY(N'ProductMajorVersion')) >= 11 AND (
    IS_SRVROLEMEMBER(N'sysadmin') = 1
    OR (TRY_CONVERT(int, SERVERPROPERTY(N'ProductMajorVersion')) BETWEEN 11 AND 15 AND HAS_PERMS_BY_NAME(NULL, NULL, N'VIEW SERVER STATE') = 1)
    OR (TRY_CONVERT(int, SERVERPROPERTY(N'ProductMajorVersion')) >= 16 AND HAS_PERMS_BY_NAME(NULL, NULL, N'VIEW SERVER PERFORMANCE STATE') = 1)
) THEN 1 ELSE 0 END"#;

#[doc(hidden)]
pub const SESSION_VISIBILITY_ERROR: &str = "SQL session visibility cannot be proven: require sysadmin or VIEW SERVER STATE (SQL2012-2019) / VIEW SERVER PERFORMANCE STATE (SQL2022 and later); NULL or unsupported SQL version refuses. No infobase application account is required";

/// No DECLARE statements: the same guard may be repeated in one SQL batch.
#[doc(hidden)]
pub fn session_visibility_gate(code: u32) -> String {
    format!(
        "IF ({SESSION_VISIBILITY_PREDICATE}) <> 1 THROW {code}, N'{SESSION_VISIBILITY_ERROR}', 1;\n"
    )
}

/// Direct LIVE cannot use an unbound RAS inventory to admit target SQL handles.
/// This counts idle sessions too, and is never bypassed by --interrupt-sessions.
pub(crate) fn unbound_live_session_gate(database: &str) -> String {
    let database = database.replace('\'', "''");
    format!(
        "{}IF EXISTS (SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID(N'{database}')) THROW 57239, 'unbound RAS summary cannot exempt actual SQL target sessions, including idle; live operation refused', 1;\n",
        session_visibility_gate(57270)
    )
}

#[doc(hidden)]
pub fn refuse_unbound_live_sessions(sql: &SqlExec, database: &str) -> Result<()> {
    let SqlBackend::Client(client) = sql.backend() else {
        return Ok(());
    };
    if !client
        .query_rows(&foreign_sessions_query(database, &[]), &[])?
        .is_empty()
    {
        bail!(
            "live operation refused before publication: unbound RAS summary cannot exempt actual SQL target sessions, including idle; close target SQL sessions and retry"
        );
    }
    Ok(())
}

/// The statement of an exclusive activation that refuses when the database has
/// a session other than its own: `THROW code, message`.
///
/// `own` are the worker processes that hold the infobase only for RAS
/// connections ([`own_ras_processes_for_exclusive`]). Their `1CV83 Server` SQL
/// sessions are left out while they are idle -- `sleeping`, no open
/// transaction -- because the tool's own RAS verification made the process open
/// them; a session of that program that runs or holds a transaction, and every
/// session of another program or another process, still refuses. Without `own`
/// the statement counts every session, as it always did.
///
/// One case is not caught: a user who signs in through the same process in the
/// seconds between the cluster query and the transaction, while the sessions
/// stay idle.
pub fn exclusive_session_gate(code: u32, message: &str, own: &[OwnRasProcess]) -> String {
    let exempt = session_exemption(own);
    format!(
        "{}IF EXISTS (SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID(){exempt}) THROW {code}, '{}', 1;",
        session_visibility_gate(57270),
        message.replace('\'', "''")
    )
}

/// The sessions the exclusive gates leave out, as a condition to append to a
/// `WHERE` over `sys.dm_exec_sessions`: none when `own` is empty.
#[doc(hidden)]
pub fn session_exemption(own: &[OwnRasProcess]) -> String {
    if own.is_empty() {
        String::new()
    } else {
        let mut by_host = BTreeMap::<&str, Vec<u32>>::new();
        for process in own {
            by_host.entry(&process.host).or_default().push(process.pid);
        }
        let alternatives = by_host
            .iter()
            .map(|(host, pids)| {
                format!(
                    "(ISNULL(host_name,N'')=N'{}' AND ISNULL(host_process_id,-1) IN ({}))",
                    host.replace('\'', "''"),
                    pids.iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(",")
                )
            })
            .collect::<Vec<_>>()
            .join(" OR ");
        format!(
            " AND NOT (ISNULL(program_name,N'')=N'1CV83 Server' AND status=N'sleeping' AND open_transaction_count=0 AND ({alternatives}))"
        )
    }
}

/// The sessions the gate of an exclusive activation would count, as a query for
/// a connection that is not on the database: `session_id, login, host, program,
/// status`. Same condition as [`exclusive_session_gate`].
pub fn foreign_sessions_query(database: &str, own: &[OwnRasProcess]) -> String {
    format!(
        "{}SELECT session_id, ISNULL(login_name,N''), ISNULL(host_name,N''), ISNULL(program_name,N''), status FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID(N'{}'){} ORDER BY session_id",
        session_visibility_gate(57270),
        database.replace('\'', "''"),
        session_exemption(own)
    )
}

/// For an exclusive activation: refuses, before anything is staged, a database
/// that has a session the gate of the activation would count.
///
/// The gate inside the transaction stays the last word; this only moves its
/// refusal before the stage, so that it leaves `ConfigSave` as it was (#409: an
/// apply refused by the gate used to leave the stage behind). A connection
/// through `--sqlcmd` cannot ask; it is left to the gate.
pub fn refuse_foreign_sessions(sql: &SqlExec, database: &str, own: &[OwnRasProcess]) -> Result<()> {
    let SqlBackend::Client(client) = sql.backend() else {
        return Ok(());
    };
    let rows = client
        .query_rows(&foreign_sessions_query(database, own), &[])
        .context("failed to look at the sessions of the database")?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut listed = Vec::new();
    for row in rows.iter().take(5) {
        listed.push(format!(
            "session {} of {:?} on {:?} ({:?}, {})",
            row.i64(0)?,
            row.text(1)?,
            row.text(2)?,
            row.text(3)?,
            row.text(4)?
        ));
    }
    bail!(
        "exclusive activation refused before any write: the database has {} other session(s) ({}); end them, or activate `online`",
        rows.len(),
        listed.join("; ")
    );
}

fn run_rac_bounded<I>(rac: &Path, args: I) -> Result<String>
where
    I: IntoIterator<Item = String>,
{
    let mut command = Command::new(rac);
    command.args(args);
    let output = bounded_output(&mut command)
        .with_context(|| format!("failed to launch rac at {}", rac.display()))?;
    if !output.status.success() {
        bail!(
            "rac database binding query failed: stdout={} stderr={}",
            output.stdout,
            output.stderr
        );
    }
    Ok(output.stdout)
}

fn parse_rac_blocks(text: &str) -> Vec<BTreeMap<String, String>> {
    let mut blocks = Vec::new();
    let mut current = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            current.insert(
                key.trim().to_owned(),
                value.trim().trim_matches('"').to_owned(),
            );
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
}

fn require_registered_database(
    registrations: &[BTreeMap<String, String>],
    infobase_id: &str,
    sql_server: &str,
    database: &str,
) -> Result<()> {
    let expected_server = normalized_sql_server(sql_server);
    let matching = registrations
        .iter()
        .filter(|entry| {
            entry
                .get("infobase")
                .is_some_and(|value| value.eq_ignore_ascii_case(infobase_id))
                && entry
                    .get("db-name")
                    .is_some_and(|value| value.eq_ignore_ascii_case(database))
                && entry
                    .get("db-server")
                    .is_some_and(|value| normalized_sql_server(value) == expected_server)
                && entry
                    .get("dbms")
                    .is_some_and(|value| value == "MSSQLServer")
        })
        .count();
    if matching != 1 {
        bail!(
            "target SQL database `{sql_server}/{database}` must match exact MSSQL infobase registration `{infobase_id}` on the verified RAS endpoint; observed {matching}"
        );
    }
    Ok(())
}

fn normalized_sql_server(value: &str) -> String {
    let normalized = value
        .trim()
        .trim_matches('"')
        .strip_prefix("tcp:")
        .unwrap_or(value.trim().trim_matches('"'))
        .to_ascii_lowercase();
    if normalized.contains(['\\', ',']) {
        return normalized;
    }
    let computer_name = std::env::var("COMPUTERNAME")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(
        normalized.as_str(),
        "." | "(local)" | "localhost" | "127.0.0.1" | "::1"
    ) || (!computer_name.is_empty() && normalized == computer_name)
    {
        "local".to_owned()
    } else {
        normalized
    }
}

fn run_probe(options: &MssqlNativeProfileVerificationOptions<'_>) -> Result<String> {
    let sql_text = "SET NOCOUNT ON;\n\
         IF OBJECT_ID(N'dbo.IBVersion', N'U') IS NULL THROW 57320, 'IBVersion table is missing', 1;\n\
         SELECT CONCAT(N'IDENTITY|', IBVersion, N'|', PlatformVersionReq) FROM dbo.IBVersion;\n\
         SELECT CONCAT(N'COLUMN|', t.name, N'|', c.column_id, N'|', c.name, N'|', TYPE_NAME(c.user_type_id), N'|', c.max_length, N'|', c.precision, N'|', c.scale, N'|', CONVERT(int, c.is_nullable))\n\
         FROM sys.tables t JOIN sys.columns c ON c.object_id = t.object_id\n\
         WHERE t.name IN (N'Config', N'ConfigSave', N'Params', N'ConfigCAS', N'ConfigCASSave')\n\
         ORDER BY t.name, c.column_id;";
    let password = match options.sql_user {
        Some(_) => Some(
            options
                .sql_pwd
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned)
                .or_else(|| {
                    std::env::var(options.sql_pwd_env)
                        .ok()
                        .filter(|value| !value.is_empty())
                })
                .ok_or_else(|| {
                    anyhow!("SQL login requires --sql-pwd or {}", options.sql_pwd_env)
                })?,
        ),
        None => {
            if options.sql_pwd.is_some_and(|value| !value.is_empty()) {
                bail!("--sql-pwd requires --sql-user");
            }
            None
        }
    };
    let Some(sqlcmd) = options.sqlcmd else {
        // The query builds each output line itself (`CONCAT`), one column a row.
        let sql = SqlExec::sql_server(SqlTarget {
            server: options.server.to_owned(),
            database: Some(options.database.to_owned()),
            login: SqlLogin::from_user(options.sql_user, password.as_deref()),
            trust_server_certificate: options.sqlcmd_trust_cert,
        })?;
        let client = sql
            .client()
            .ok_or_else(|| anyhow!("the built-in SQL client is not available"))?;
        let mut lines = String::new();
        client
            .read_rows(sql_text, &[], &mut |row| {
                lines.push_str(&row.value(0)?.to_text());
                lines.push('\n');
                if lines.len() > MAX_PROBE_OUTPUT_BYTES {
                    bail!(
                        "native profile verification output exceeds {MAX_PROBE_OUTPUT_BYTES} bytes"
                    );
                }
                Ok(())
            })
            .context("native profile verification query failed")?;
        return Ok(lines);
    };
    let mut command = Command::new(sqlcmd);
    command.arg("-S").arg(options.server);
    match (options.sql_user, password) {
        (Some(user), Some(password)) => {
            command.arg("-U").arg(user);
            command.env("SQLCMDPASSWORD", password);
        }
        _ => {
            command.arg("-E");
        }
    }
    if options.sqlcmd_trust_cert {
        command.arg("-C");
    }
    let output = bounded_output(
        command
            .arg("-d")
            .arg(options.database)
            .arg("-f")
            .arg("65001")
            .arg("-b")
            .arg("-h")
            .arg("-1")
            .arg("-W")
            .arg("-w")
            .arg("65535")
            .arg("-Q")
            .arg(sql_text),
    )
    .with_context(|| format!("failed to launch sqlcmd at {}", sqlcmd.display()))?;
    if !output.status.success() {
        bail!(
            "native profile verification query failed: stdout={} stderr={}",
            output.stdout,
            output.stderr
        );
    }
    Ok(output.stdout)
}

fn parse_probe(output: &str) -> Result<NativeStorageProbe> {
    let mut identity = None;
    let mut columns = Vec::new();
    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        if let Some(value) = line.strip_prefix("IDENTITY|") {
            if identity.is_some() {
                bail!("IBVersion must contain exactly one row");
            }
            let fields = value.split('|').collect::<Vec<_>>();
            if fields.len() != 2 {
                bail!("native profile identity row has an unexpected shape");
            }
            identity = Some((fields[0].parse::<i32>()?, fields[1].parse::<i32>()?));
        } else if line.starts_with("COLUMN|") {
            if line.split('|').count() != 9 {
                bail!("native storage column row has an unexpected shape");
            }
            columns.push(line.to_owned());
        } else {
            bail!("native profile verification returned unexpected output: {line}");
        }
    }
    let (ib_version, platform_version_req) =
        identity.ok_or_else(|| anyhow!("IBVersion returned no identity row"))?;
    Ok(NativeStorageProbe {
        ib_version,
        platform_version_req,
        columns,
    })
}

/// Compares one live observation with the value the profile declares. A profile
/// that declares no value for the key fails closed: a write must never rely on
/// an unevidenced storage shape.
fn require_declared_fingerprint(
    profile: &EffectiveProfile,
    key: &str,
    observed: &str,
) -> Result<()> {
    match profile.fingerprints.get(key) {
        Some(declared) if declared.value == observed => Ok(()),
        Some(declared) => bail!(
            "live `{key}` is `{observed}` but platform profile `{}` declares `{}`",
            profile.id.as_str(),
            declared.value
        ),
        None => bail!(
            "platform profile `{}` declares no `{key}` fingerprint; native writes stay closed until it is evidenced",
            profile.id.as_str()
        ),
    }
}

/// The measured five-table column contract shared by read-only verification
/// and the transactional precondition, so they cannot admit different shapes.
fn expected_storage_columns_for(required_tables: &[&str]) -> Vec<String> {
    let expected_columns = [
        (1, "FileName", "nvarchar", 256, 0, 0, 0),
        (2, "Creation", "datetime2", 6, 19, 0, 0),
        (3, "Modified", "datetime2", 6, 19, 0, 0),
        (4, "Attributes", "smallint", 2, 5, 0, 0),
        (5, "DataSize", "bigint", 8, 19, 0, 0),
        (6, "BinaryData", "varbinary", -1, 0, 0, 0),
        (7, "PartNo", "int", 4, 10, 0, 0),
    ];
    required_tables
        .iter()
        .flat_map(|table| {
            expected_columns.iter().map(move |column| {
                format!(
                    "COLUMN|{table}|{}|{}|{}|{}|{}|{}|{}",
                    column.0, column.1, column.2, column.3, column.4, column.5, column.6
                )
            })
        })
        .collect()
}

fn expected_storage_columns() -> Vec<String> {
    expected_storage_columns_for(&[
        "Config",
        "ConfigCAS",
        "ConfigCASSave",
        "ConfigSave",
        "Params",
    ])
}

/// Recheck the same measured column contract inside a caller's publication
/// transaction. The caller must already hold its storage table locks.
pub fn storage_column_precondition_sql() -> String {
    // Files uses the same seven-column row contract. It is checked for
    // publication without changing the historical five-table profile hash.
    let expected = expected_storage_columns_for(&[
        "Config",
        "ConfigCAS",
        "ConfigCASSave",
        "ConfigSave",
        "Files",
        "Params",
    ]);
    let values = expected
        .iter()
        .map(|line| format!("(N'{}')", line.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join(",");
    let body = format!(
        "IF @@TRANCOUNT=0 THROW 57304,'storage profile guard requires a transaction',1;\nDECLARE @expected TABLE(Line nvarchar(max) COLLATE Latin1_General_100_BIN2 NOT NULL);\nINSERT INTO @expected VALUES {values};\nDECLARE @actual TABLE(Line nvarchar(max) COLLATE Latin1_General_100_BIN2 NOT NULL);\nINSERT INTO @actual SELECT CONCAT(N'COLUMN|',t.name,N'|',c.column_id,N'|',c.name,N'|',TYPE_NAME(c.user_type_id),N'|',c.max_length,N'|',c.precision,N'|',c.scale,N'|',CONVERT(int,c.is_nullable)) FROM sys.tables t JOIN sys.columns c ON c.object_id=t.object_id WHERE t.name IN(N'Config',N'ConfigCAS',N'ConfigCASSave',N'ConfigSave',N'Files',N'Params');\nIF (SELECT COUNT_BIG(*) FROM @actual)<>{} OR EXISTS(SELECT Line FROM @actual EXCEPT SELECT Line FROM @expected) THROW 57304,'storage columns differ from the evidenced platform profile',1;\n",
        expected.len()
    );
    format!("EXEC sys.sp_executesql N'{}';\n", body.replace('\'', "''"))
}

/// Compare the exact column layout and the profile's identity fingerprints.
fn check_probe_against_profile(
    claimed: MssqlNativePlatformProfile,
    probe: &NativeStorageProbe,
) -> Result<String> {
    let expected = expected_storage_columns();
    if probe.columns != expected {
        bail!("native storage schema does not exactly match the evidenced five-table fingerprint");
    }
    let mut digest = Sha256::new();
    digest.update(format!(
        "IBVersion|{}|{}\n",
        probe.ib_version, probe.platform_version_req
    ));
    for line in &probe.columns {
        digest.update(line.as_bytes());
        digest.update(b"\n");
    }
    let observed_fingerprint = format!("{:x}", digest.finalize());
    let observed_ib_version = format!("{}|{}", probe.ib_version, probe.platform_version_req);
    let profile = claimed.effective_profile()?;
    require_declared_fingerprint(&profile, FINGERPRINT_IB_VERSION, &observed_ib_version)?;
    require_declared_fingerprint(&profile, FINGERPRINT_CONFIG_SCHEMA, &observed_fingerprint)?;
    Ok(observed_fingerprint)
}

fn verify_probe(
    claimed: MssqlNativePlatformProfile,
    agent_build: &str,
    probe: NativeStorageProbe,
    binding: RasDatabaseBinding,
) -> Result<MssqlNativeProfileVerification> {
    let claimed_build = claimed
        .id()
        .strip_prefix("platform-")
        .expect("closed platform profile has a platform- prefix");
    let storage_schema_sha256 = check_probe_against_profile(claimed, &probe)?;
    if agent_build != claimed_build {
        bail!(
            "claimed platform profile `{}` does not match RAS agent build `{agent_build}`",
            claimed.id()
        );
    }
    Ok(MssqlNativeProfileVerification {
        claimed_platform_profile: claimed.id().to_owned(),
        verified_platform_profile: format!("platform-{agent_build}"),
        storage_schema_sha256,
        ib_version: probe.ib_version,
        platform_version_req: probe.platform_version_req,
        verified_cluster_id: binding.cluster_id,
        verified_infobase_id: binding.infobase_id,
        identity_source: binding.evidence.source(),
        physical_database_binding_verified: matches!(
            binding.evidence,
            RasIdentityEvidence::PhysicalDatabaseRegistration
        ),
    })
}

/// What a SQL-only verification of the storage layout established.
#[derive(Debug, Clone, Serialize)]
pub struct MssqlStorageVerification {
    pub claimed_platform_profile: String,
    pub storage_schema_sha256: String,
    pub ib_version: i32,
    pub platform_version_req: i32,
}

/// The storage half of [`verify_mssql_native_profile`] for commands that run
/// against the database alone (no cluster, no RAS): the live column layout of
/// the five configuration tables and `IBVersion` must equal what the claimed
/// profile declares, and the profile must admit the own exclusive apply
/// (`mssql.config.apply`).
/// The platform *build* is then the caller's claim, not an observation.
pub fn verify_mssql_storage_profile(
    claimed: MssqlNativePlatformProfile,
    client: &dyn crate::sql::SqlClient,
    database: &str,
) -> Result<MssqlStorageVerification> {
    claimed.require_config_apply_supported()?;
    observe_mssql_storage_profile(claimed, client, database)
}

/// Verify storage for first-only or full exclusive apply. The caller must
/// separately require an uninitialized active configuration before writing.
pub fn verify_initial_mssql_storage_profile(
    claimed: MssqlNativePlatformProfile,
    client: &dyn crate::sql::SqlClient,
    database: &str,
) -> Result<MssqlStorageVerification> {
    claimed.require_initial_config_apply_supported()?;
    observe_mssql_storage_profile(claimed, client, database)
}

pub(crate) fn observe_mssql_storage_profile(
    claimed: MssqlNativePlatformProfile,
    client: &dyn crate::sql::SqlClient,
    database: &str,
) -> Result<MssqlStorageVerification> {
    let db = format!("[{}]", database.replace(']', "]]"));
    let sql_text = format!(
        "SET NOCOUNT ON;
         IF OBJECT_ID(N'{db}.dbo.IBVersion', N'U') IS NULL THROW 57320, 'IBVersion table is missing', 1;
         SELECT CONCAT(N'IDENTITY|', IBVersion, N'|', PlatformVersionReq) FROM {db}.dbo.IBVersion;
         SELECT CONCAT(N'COLUMN|', t.name, N'|', c.column_id, N'|', c.name, N'|', TYPE_NAME(c.user_type_id), N'|', c.max_length, N'|', c.precision, N'|', c.scale, N'|', CONVERT(int, c.is_nullable))
         FROM {db}.sys.tables t JOIN {db}.sys.columns c ON c.object_id = t.object_id
         WHERE t.name IN (N'Config', N'ConfigSave', N'Params', N'ConfigCAS', N'ConfigCASSave')
         ORDER BY t.name, c.column_id;"
    );
    let mut lines = String::new();
    client
        .read_rows(&sql_text, &[], &mut |row| {
            lines.push_str(&row.value(0)?.to_text());
            lines.push('\n');
            if lines.len() > MAX_PROBE_OUTPUT_BYTES {
                bail!("native profile verification output exceeds {MAX_PROBE_OUTPUT_BYTES} bytes");
            }
            Ok(())
        })
        .context("native profile verification query failed")?;
    let probe = parse_probe(&lines)?;
    let storage_schema_sha256 = check_probe_against_profile(claimed, &probe)?;
    Ok(MssqlStorageVerification {
        claimed_platform_profile: claimed.id().to_owned(),
        storage_schema_sha256,
        ib_version: probe.ib_version,
        platform_version_req: probe.platform_version_req,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn dynamic_85_root_restamp_uses_native_bounded_rows_and_refuses_other_layouts() {
        let profile = MssqlNativePlatformProfile::Platform8_5_1_1150;
        let old =
            include_bytes!("../../../tests/fixtures/platform85-dynamic/root-active.native.bin");
        let new =
            include_bytes!("../../../tests/fixtures/platform85-dynamic/root-staged.native.bin");
        assert_ne!(old, new);
        assert!(profile.accepts_dynamic_root_restamp(old, new));
        assert!(
            !MssqlNativePlatformProfile::Platform8_3_27_2214.accepts_dynamic_root_restamp(old, new)
        );
        assert!(
            !MssqlNativePlatformProfile::Platform8_3_27_1989.accepts_dynamic_root_restamp(old, new)
        );
        let new = std::str::from_utf8(new).unwrap();
        for invalid in [
            new.replacen("{2,", "{3,", 1),
            new.replacen("66193438", "76193438", 1),
            new.replacen("66193438-abc5", "66193438-ABC5", 1),
            new.replacen("PiyN", "QiyN", 1),
            format!(
                "{{2,66193438-abc5-410b-a1f1-a204102d1a62,{}}}",
                ibcmd_1c_text::encode_base64(&[0; 112])
            ),
            format!(
                "{{2,66193438-abc5-410b-a1f1-a204102d1a62,{}}}",
                ibcmd_1c_text::encode_base64(&[0; 144])
            ),
            format!(
                "{{2,66193438-abc5-410b-a1f1-a204102d1a62,{}}}",
                "A".repeat(1024)
            ),
            "{2,66193438-abc5-410b-a1f1-a204102d1a62,}".to_owned(),
            format!("\u{2003}{new}"),
            format!("{new}\u{2003}"),
            format!("{}{new}", " ".repeat(4096)),
            format!("{new}{}", "\r\n".repeat(2048)),
        ] {
            assert!(
                !profile.accepts_dynamic_root_restamp(old, invalid.as_bytes()),
                "{invalid}"
            );
        }
        assert!(!profile.accepts_dynamic_root_restamp(b"invalid", new.as_bytes()));
    }

    // What `rac` printed on the lab cluster (8.3.27.2214) for the clone that
    // the tool's own verification had opened: one RAS connection, two worker
    // processes.
    const RAS_CONNECTIONS: &str = "connection     : d243edc4-d9a1-43b5-8b19-910671df20fd\nconn-id        : 104390\nhost           : DESKTOP-SMI5N4O\nprocess        : 68c054ba-34d3-4900-9c08-ead9756a9cf1\ninfobase       : 3855ed5b-ea8f-4960-a88e-6f746c8a5601\napplication    : \"RAS\"\nconnected-at   : 2026-09-30T01:28:35\nsession-number : 0\nblocked-by-ls  : 0\n";
    const RAS_PROCESSES: &str = "process              : 68c054ba-34d3-4900-9c08-ead9756a9cf1\nhost                 : DESKTOP-SMI5N4O\nport                 : 2560\npid                  : 22608\nturned-on            : yes\nrunning              : yes\nconnections          : 14\n\nprocess              : 5f8f3e05-2c7b-4ebf-8d6e-b0e6eed2b64a\nhost                 : DESKTOP-SMI5N4O\nport                 : 2564\npid                  : 110352\nturned-on            : yes\nrunning              : yes\nconnections          : 10\n";

    fn clients_of(connections: &str, sessions: &str, processes: &str) -> RasInfobaseClients {
        infobase_clients(
            &parse_rac_blocks(connections),
            &parse_rac_blocks(sessions),
            &parse_rac_blocks(processes),
        )
    }

    fn own(host: &str, pid: u32) -> OwnRasProcess {
        OwnRasProcess {
            host: host.to_owned(),
            pid,
        }
    }

    #[test]
    fn a_ras_connection_alone_is_no_client_and_names_its_process() {
        let found = clients_of(RAS_CONNECTIONS, "", RAS_PROCESSES);
        assert!(found.clients.is_empty(), "{:?}", found.clients);
        assert_eq!(
            found.ras_only_processes,
            BTreeSet::from([own("DESKTOP-SMI5N4O", 22608)])
        );
    }

    #[test]
    fn a_client_connection_or_session_is_counted_and_takes_its_process_out() {
        // The same process also carries a client of the infobase.
        let with_client = format!(
            "{RAS_CONNECTIONS}\nconnection     : 5d6d5f08-6c7c-4d4b-8f2e-000000000001\nconn-id        : 104391\nhost           : DESKTOP-SMI5N4O\nprocess        : 68c054ba-34d3-4900-9c08-ead9756a9cf1\ninfobase       : 3855ed5b-ea8f-4960-a88e-6f746c8a5601\napplication    : \"1CV8C\"\nconnected-at   : 2026-09-30T01:30:00\nsession-number : 3\nblocked-by-ls  : 0\n"
        );
        let found = clients_of(&with_client, "", RAS_PROCESSES);
        assert_eq!(found.clients.len(), 1);
        assert!(found.clients[0].contains("1CV8C"), "{:?}", found.clients);
        assert!(found.ras_only_processes.is_empty());

        // A session with no connection listed still counts.
        let found = clients_of(
            RAS_CONNECTIONS,
            "session        : 1\nsession-id     : 7\ninfobase       : 3855ed5b-ea8f-4960-a88e-6f746c8a5601\nconnection     : 5d6d5f08-6c7c-4d4b-8f2e-000000000001\nprocess        : 5f8f3e05-2c7b-4ebf-8d6e-b0e6eed2b64a\nuser-name      : Иванов\napp-id         : 1CV8C\n",
            RAS_PROCESSES,
        );
        assert_eq!(found.clients.len(), 1);
        assert_eq!(
            found.ras_only_processes,
            BTreeSet::from([own("DESKTOP-SMI5N4O", 22608)])
        );

        // No application name is not RAS.
        let unnamed = RAS_CONNECTIONS.replace("application    : \"RAS\"\n", "");
        let found = clients_of(&unnamed, "", RAS_PROCESSES);
        assert_eq!(found.clients.len(), 1);
        assert!(found.ras_only_processes.is_empty());
    }

    #[test]
    fn an_empty_cluster_answer_means_no_client_and_nothing_to_leave_out() {
        let found = clients_of("", "", RAS_PROCESSES);
        assert!(found.clients.is_empty());
        assert!(found.ras_only_processes.is_empty());
    }

    #[test]
    fn session_visibility_precedes_every_zero_session_admission_read() {
        for sql in [
            unbound_live_session_gate("lab"),
            exclusive_session_gate(57209, "no other sessions", &[]),
            foreign_sessions_query("lab", &[]),
        ] {
            let permission = sql.find("VIEW SERVER PERFORMANCE STATE").expect(
                "an empty DMV result must not admit a caller that sees only its own session",
            );
            assert!(permission < sql.find("FROM sys.dm_exec_sessions").unwrap());
            assert!(sql.contains("VIEW SERVER STATE"));
            assert!(sql.contains("IS_SRVROLEMEMBER"));
            assert!(
                sql.contains("THEN 1 ELSE 0 END"),
                "NULL permission/version must refuse"
            );
            assert!(
                !sql.contains("DECLARE"),
                "gate may occur more than once in a batch"
            );
        }
    }

    #[test]
    fn the_pre_stage_query_counts_what_the_gate_counts() {
        let own = [own("DESKTOP-SMI5N4O", 22608)];
        let gate = exclusive_session_gate(57209, "m", &own);
        let query = foreign_sessions_query("lab'db", &own);
        // The same condition, on the named database instead of the current one.
        let condition = gate
            .split_once("WHERE ")
            .and_then(|(_, rest)| rest.split_once(") THROW"))
            .map(|(condition, _)| condition.replace("DB_ID()", "DB_ID(N'lab''db')"))
            .unwrap();
        assert!(query.contains(&condition), "{query}\n{condition}");
        assert!(
            query
                .strip_prefix(&session_visibility_gate(57270))
                .unwrap()
                .starts_with("SELECT session_id, ISNULL(login_name,N'')")
        );
        assert!(query.ends_with(" ORDER BY session_id"));
        // No process named: every session.
        let plain = foreign_sessions_query("db", &[]);
        assert!(plain.contains("database_id=DB_ID(N'db') ORDER BY session_id"));
        assert!(!plain.contains("1CV83 Server"));
    }

    #[test]
    fn the_exclusive_gate_counts_every_session_unless_told_which_are_the_rac_sessions() {
        assert_eq!(
            exclusive_session_gate(
                57209,
                "exclusive activation requires no other database sessions",
                &[]
            ),
            format!(
                "{}IF EXISTS (SELECT 1 FROM sys.dm_exec_sessions WHERE is_user_process=1 AND session_id<>@@SPID AND database_id=DB_ID()) THROW 57209, 'exclusive activation requires no other database sessions', 1;",
                session_visibility_gate(57270)
            )
        );
        let text = exclusive_session_gate(
            57209,
            "no other sessions",
            &[
                own("DESKTOP-SMI5N4O", 22608),
                own("DESKTOP-SMI5N4O", 110352),
                own("o'host", 7),
            ],
        );
        assert!(text.contains("AND NOT (ISNULL(program_name,N'')=N'1CV83 Server' AND status=N'sleeping' AND open_transaction_count=0 AND ("));
        assert!(text.contains(
            "(ISNULL(host_name,N'')=N'DESKTOP-SMI5N4O' AND ISNULL(host_process_id,-1) IN (22608,110352))"
        ));
        assert!(
            text.contains(
                "(ISNULL(host_name,N'')=N'o''host' AND ISNULL(host_process_id,-1) IN (7))"
            )
        );
        assert!(text.ends_with(") THROW 57209, 'no other sessions', 1;"));
    }

    /// A real child process rejects credential forwarding and the authenticated
    /// `infobase info` route. The independent SQL probe is supplied as rows.
    #[test]
    fn direct_profile_uses_summary_without_infobase_credentials() {
        if run_isolated_profile_test(
            "mssql_platform_profile::tests::direct_profile_uses_summary_without_infobase_credentials",
        ) {
            return;
        }
        let scratch = ProfileToolsDir::new();
        let ib = "b38d6f6a-d849-42be-bdba-b88dc9a11461";
        let cluster = Uuid::new_v4();
        let rac = fake_profile_tool(
            &scratch.0,
            "rac",
            &format!("infobase : {ib}\nname : logical-registration-name\n"),
            true,
        );
        let mut probe = "IDENTITY|7|80313\n".to_owned();
        for column in evidenced_probe().columns {
            probe.push_str(&column);
            probe.push('\n');
        }
        for (user, password) in [
            (None, None),
            (None, Some("unused-password")),
            (Some("unused-user"), Some("unused-password")),
        ] {
            let verified = verify_direct_mssql_native_profile_with_probe(
                MssqlNativePlatformProfile::Platform8_5_1_1150,
                MssqlNativeProfileVerificationOptions {
                    sqlcmd: None,
                    rac: &rac,
                    ras_endpoint: "localhost:3545",
                    server: "independently-selected-sql",
                    database: "physical-sql-name",
                    cluster_id: Some(cluster),
                    infobase_id: Some(ib.parse().unwrap()),
                    infobase_user: user,
                    infobase_pwd: password,
                    sql_user: None,
                    sql_pwd: None,
                    sql_pwd_env: "UNUSED_AUTH_TEST_PASSWORD",
                    sqlcmd_trust_cert: false,
                },
                |options| {
                    assert_eq!(options.server, "independently-selected-sql");
                    assert_eq!(options.database, "physical-sql-name");
                    Ok(probe.clone())
                },
            )
            .expect("direct SQL verification needs cluster summary, never an infobase account");
            assert!(!verified.physical_database_binding_verified);
            assert_eq!(verified.verified_cluster_id, cluster);
            assert_eq!(verified.verified_infobase_id.to_string(), ib);
            assert_eq!(
                verified.identity_source,
                "rac_agent_exact_build_plus_cluster_summary_plus_independent_live_sql_schema"
            );
        }
    }

    #[test]
    fn unbound_registration_never_exempts_a_shared_worker_sql_session() {
        let name = "mssql_platform_profile::tests::unbound_registration_never_exempts_a_shared_worker_sql_session";
        if run_isolated_profile_test(name) {
            return;
        }
        let scratch = ProfileToolsDir::new();
        let rac = inventory_rac(&scratch.0);
        let exemptions = own_ras_processes_for_exclusive(
            &rac,
            "unused-endpoint",
            Uuid::new_v4(),
            Uuid::new_v4(),
        )
        .unwrap();
        assert!(
            exemptions.is_empty(),
            "logical RAS registration must not exempt a PID shared with the selected SQL target: {exemptions:?}"
        );
        let gate = exclusive_session_gate(57209, "exclusive", &exemptions);
        assert!(!gate.contains("shared-host"));
        assert!(!gate.contains("host_process_id"));
        let mut verified = verify_probe(
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            "8.3.27.2214",
            evidenced_probe(),
            test_binding(),
        )
        .unwrap();
        assert_eq!(
            own_ras_processes_for_verified_exclusive(&rac, "unused", &verified).unwrap(),
            vec![own("shared-host", 12345)]
        );
        verified.physical_database_binding_verified = false;
        assert!(
            own_ras_processes_for_verified_exclusive(&rac, "unused", &verified)
                .unwrap()
                .is_empty()
        );
    }

    fn inventory_rac(dir: &Path) -> std::path::PathBuf {
        let path = fake_profile_tool(dir, "inventory-rac", "", false);
        #[cfg(windows)]
        let script = r#"@echo off
if "%~1 %~2"=="connection list" (echo application : RAS&echo process : shared-worker&exit /b 0)
if "%~1 %~2"=="session list" exit /b 0
if "%~1 %~2"=="process list" (echo process : shared-worker&echo host : shared-host&echo pid : 12345&exit /b 0)
exit /b 23
"#.replace('\n', "\r\n");
        #[cfg(unix)]
        let script = r#"#!/bin/sh
case "$1 $2" in
'connection list') printf 'application : RAS\nprocess : shared-worker\n';;
'session list') :;;
'process list') printf 'process : shared-worker\nhost : shared-host\npid : 12345\n';;
*) exit 23;;
esac
"#;
        std::fs::write(&path, script).unwrap();
        path
    }

    #[test]
    #[should_panic(expected = "isolated profile regression must execute exactly one passing test")]
    fn final_admission_isolated_helper_rejects_nonexistent_exact_filter() {
        run_isolated_profile_test("mssql_platform_profile::tests::this_test_does_not_exist_582");
    }

    // rac_process deliberately owns one original child at a time. Run each
    // process regression in its own harness process so parallel tests cannot
    // create false failures or poison other readiness tests.
    pub(crate) fn run_isolated_profile_test(name: &str) -> bool {
        const MARKER: &str = "IBCMD_ISOLATED_PROFILE_TEST";
        if std::env::var(MARKER).ok().as_deref() == Some(name) {
            return false;
        }
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env(MARKER, name)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "isolated profile regression failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout
                .lines()
                .any(|line| line.starts_with("test result: ok. 1 passed; 0 failed; 0 ignored;")),
            "isolated profile regression must execute exactly one passing test: {stdout}"
        );
        true
    }

    #[test]
    fn summary_requires_one_named_exact_uuid_and_rejects_ambiguous_output() {
        let id = Uuid::new_v4();
        let good = format!("infobase : {id}\nname : LogicalName\ndescr : \"\"\n");
        require_infobase_summary(&good, id).unwrap();
        for bad in [
            String::new(),
            good.replace(&id.to_string(), &Uuid::new_v4().to_string()),
            good.replace("name : LogicalName\n", ""),
            format!("{good}\n{good}"),
            format!("{good}unexpected"),
            good.replace("LogicalName", ""),
        ] {
            assert!(require_infobase_summary(&bad, id).is_err(), "{bad}");
        }
    }

    pub(crate) struct ProfileToolsDir(pub(crate) std::path::PathBuf);
    impl ProfileToolsDir {
        pub(crate) fn new() -> Self {
            let path = std::env::temp_dir().join(format!("ibcmd-profile-auth-{}", Uuid::new_v4()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for ProfileToolsDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(any(windows, unix))]
    pub(crate) fn fake_profile_tool(
        dir: &Path,
        name: &str,
        output: &str,
        rac: bool,
    ) -> std::path::PathBuf {
        #[cfg(windows)]
        {
            let path = dir.join(format!("{name}.cmd"));
            let mut script = "@echo off\r\n".to_owned();
            if rac {
                script
                    .push_str("if \"%~1 %~2\"==\"agent version\" (echo 8.5.1.1150&exit /b 0)\r\n");
                script.push_str("if not \"%~1 %~2 %~3\"==\"infobase summary info\" exit /b 23\r\n");
                script.push_str("echo %* | findstr /C:\"--infobase-user\" /C:\"--infobase-pwd\" >nul && exit /b 24\r\n");
            }
            for line in output.lines() {
                script.push_str(&format!("echo {}\r\n", line.replace('|', "^|")));
            }
            script.push_str("exit /b 0\r\n");
            std::fs::write(&path, script).unwrap();
            path
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(name);
            let mut script = "#!/bin/sh\n".to_owned();
            if rac {
                script.push_str(
                    "if [ \"$1 $2\" = 'agent version' ]; then echo 8.5.1.1150; exit 0; fi\n",
                );
                script.push_str("[ \"$1 $2 $3\" = 'infobase summary info' ] || exit 23\n");
                script.push_str(
                    "case \"$*\" in *--infobase-user*|*--infobase-pwd*) exit 24;; esac\n",
                );
            }
            script.push_str(&format!(
                "cat <<'PROFILE_TEST_OUTPUT'\n{output}PROFILE_TEST_OUTPUT\n"
            ));
            std::fs::write(&path, script).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
            path
        }
    }

    fn test_binding() -> RasDatabaseBinding {
        RasDatabaseBinding {
            cluster_id: Uuid::nil(),
            infobase_id: Uuid::nil(),
            evidence: RasIdentityEvidence::PhysicalDatabaseRegistration,
        }
    }

    fn evidenced_probe() -> NativeStorageProbe {
        let mut columns = Vec::new();
        let shapes = [
            (1, "FileName", "nvarchar", 256, 0, 0, 0),
            (2, "Creation", "datetime2", 6, 19, 0, 0),
            (3, "Modified", "datetime2", 6, 19, 0, 0),
            (4, "Attributes", "smallint", 2, 5, 0, 0),
            (5, "DataSize", "bigint", 8, 19, 0, 0),
            (6, "BinaryData", "varbinary", -1, 0, 0, 0),
            (7, "PartNo", "int", 4, 10, 0, 0),
        ];
        for table in [
            "Config",
            "ConfigCAS",
            "ConfigCASSave",
            "ConfigSave",
            "Params",
        ] {
            for shape in shapes {
                columns.push(format!(
                    "COLUMN|{table}|{}|{}|{}|{}|{}|{}|{}",
                    shape.0, shape.1, shape.2, shape.3, shape.4, shape.5, shape.6
                ));
            }
        }
        NativeStorageProbe {
            ib_version: 7,
            platform_version_req: 80313,
            columns,
        }
    }

    #[test]
    fn sql_2342_initial_admission_is_bound_to_the_original_fingerprint() -> Result<()> {
        let profile = MssqlNativePlatformProfile::Platform8_3_27_2342;
        profile.require_initial_config_apply_supported()?;
        profile.require_service_refresh_supported()?;
        let declaration = profile.effective_profile()?;
        require_declared_fingerprint(&declaration, FINGERPRINT_IB_VERSION, "7|80313")?;
        assert!(require_declared_fingerprint(&declaration, FINGERPRINT_IB_VERSION, "7|0").is_err());
        assert!(profile.require_config_apply_supported().is_err());
        assert!(profile.require_config_apply_dynamic_supported().is_err());
        assert!(profile.require_main_write_supported().is_err());
        assert!(profile.require_existing_catalog_apply_supported().is_err());
        assert!(
            profile
                .require_portable_existing_module_supported()
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn write_policy_comes_from_the_bundled_profile_declaration() {
        MssqlNativePlatformProfile::Platform8_3_27_2214
            .require_extension_write_supported()
            .expect("8.3.27.2214 extension writes are evidenced");
        MssqlNativePlatformProfile::Platform8_3_27_2214
            .require_main_write_supported()
            .expect("8.3.27.2214 main writes are evidenced");

        // 8.3.27.1989 keeps its read evidence but declares no write capability.
        let undeclared = MssqlNativePlatformProfile::Platform8_3_27_1989
            .require_main_write_supported()
            .expect_err("an undeclared capability must fail closed");
        assert!(undeclared.to_string().contains("is not declared"));

        let explicit = MssqlNativePlatformProfile::Platform8_5_1_1150
            .require_main_write_supported()
            .expect_err("8.5 main activation must fail closed");
        assert!(explicit.to_string().contains("explicitly unsupported"));
        MssqlNativePlatformProfile::Platform8_5_1_1150
            .require_extension_write_supported()
            .expect("exact 8.5 extension writes have independent native evidence");
    }

    #[test]
    fn the_own_apply_is_declared_per_build_and_apart_from_main_write() {
        // the own exclusive apply has a capability of its own: 8.5.1 leaves
        // main-configuration writes (the live generation switch) unsupported and
        // still admits the apply, once it was compared with the native one there
        MssqlNativePlatformProfile::Platform8_3_27_2214
            .require_config_apply_supported()
            .expect("8.3.27.2214 apply is compared with the native one");
        MssqlNativePlatformProfile::Platform8_5_1_1150
            .require_config_apply_supported()
            .expect("8.5.1.1150 apply is compared with the native one");
        // 8.3.27.1989 declares no write capability of any kind
        let undeclared = MssqlNativePlatformProfile::Platform8_3_27_1989
            .require_config_apply_supported()
            .expect_err("an undeclared capability must fail closed");
        assert!(undeclared.to_string().contains("is not declared"));
    }

    #[test]
    fn initial_85_dynamic_capability_does_not_enable_other_builds_or_activation_modes() {
        let exact = MssqlNativePlatformProfile::Platform8_5_1_1150;
        exact.require_config_apply_dynamic_supported().unwrap();
        // Main activation owns ONLINE/LIVE/WORKER; they remain closed even
        // though the separately guarded drop-in dynamic publication is admitted.
        assert!(exact.require_main_write_supported().is_err());
        assert!(exact.require_extension_write_supported().is_ok());
        exact.require_config_apply_supported().unwrap(); // released 0.4 policy

        MssqlNativePlatformProfile::Platform8_3_27_2214
            .require_config_apply_dynamic_supported()
            .unwrap();
        assert!(
            MssqlNativePlatformProfile::Platform8_3_27_1989
                .require_config_apply_dynamic_supported()
                .is_err()
        );
        let initial = MssqlNativePlatformProfile::Platform8_5_1_1529;
        initial.require_initial_config_apply_supported().unwrap();
        initial
            .require_portable_existing_module_supported()
            .unwrap();
        initial.require_existing_catalog_apply_supported().unwrap();
        assert!(exact.require_existing_catalog_apply_supported().is_err());
        assert!(
            MssqlNativePlatformProfile::Platform8_5_1_1150
                .require_existing_catalog_apply_supported()
                .is_err()
        );
        assert_ne!(initial, exact);
        assert!(initial.require_config_apply_supported().is_err());
        assert!(initial.require_config_apply_dynamic_supported().is_err());
        assert!(initial.require_main_write_supported().is_err());
        assert!(initial.require_extension_write_supported().is_err());
        initial.require_extension_preview_supported().unwrap();
        initial
            .require_extension_preview_storage_format(80_324)
            .unwrap();
        assert!(initial.require_extension_storage_format(80_324).is_err());
        initial
            .require_extension_preview_storage_format(80_501)
            .unwrap();
        assert!(
            initial
                .require_extension_preview_storage_format(80_327)
                .is_err()
        );
        assert!(initial.require_extension_storage_format(80_501).is_err());
        for unknown in ["platform-8.5.1.1151", "platform-8.5"] {
            assert!(<MssqlNativePlatformProfile as ValueEnum>::from_str(unknown, false).is_err());
        }
        // The same schema never proves a different server executable build.
        assert!(verify_probe(exact, "8.5.1.1529", evidenced_probe(), test_binding()).is_err());
        assert!(verify_probe(exact, "8.3.27.2214", evidenced_probe(), test_binding()).is_err());
        assert!(verify_probe(exact, "8.5.1.1150", evidenced_probe(), test_binding()).is_ok());
    }

    #[test]
    fn rac_agent_build_parser_is_exact_and_unambiguous() {
        assert_eq!(
            parse_rac_agent_build("version : 8.5.1.1150\r\n").unwrap(),
            "8.5.1.1150"
        );
        assert!(parse_rac_agent_build("version: unknown").is_err());
        assert!(parse_rac_agent_build("8.3.27.1989 8.5.1.1150").is_err());
    }

    #[test]
    fn claimed_profile_must_match_agent_and_live_storage_shape() {
        let verified = verify_probe(
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            "8.3.27.2214",
            evidenced_probe(),
            test_binding(),
        )
        .unwrap();
        assert_eq!(verified.verified_platform_profile, "platform-8.3.27.2214");
        assert!(verified.physical_database_binding_verified);
        assert_eq!(
            verified.identity_source,
            "rac_agent_exact_build_plus_registered_infobase_plus_live_sql_schema"
        );
        assert_eq!(
            verified.storage_schema_sha256,
            "49ab07a8ddb8c87ae1bdc47b1b5342dc2341dbf99cc777ede57ad8ec539bc0a3"
        );

        let build_error = verify_probe(
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            "8.3.27.1989",
            evidenced_probe(),
            test_binding(),
        )
        .unwrap_err();
        assert!(build_error.to_string().contains("does not match RAS agent"));

        let mut wrong_schema = evidenced_probe();
        wrong_schema.columns.pop();
        let schema_error = verify_probe(
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            "8.3.27.2214",
            wrong_schema,
            test_binding(),
        )
        .unwrap_err();
        assert!(schema_error.to_string().contains("does not exactly match"));

        let mut wrong_identity = evidenced_probe();
        wrong_identity.platform_version_req = 80327;
        let identity_error = verify_probe(
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            "8.3.27.2214",
            wrong_identity,
            test_binding(),
        )
        .unwrap_err();
        assert!(
            identity_error
                .to_string()
                .contains("live `mssql.ibversion` is `7|80327`")
        );
    }

    #[test]
    fn registered_infobase_binding_is_exact_and_accepts_local_aliases() {
        let registrations = parse_rac_blocks(
            "infobase : a\ndbms : MSSQLServer\ndb-server : localhost\ndb-name : bsp\n\ninfobase : b\ndbms : MSSQLServer\ndb-server : remote\ndb-name : bsp\n",
        );
        assert!(require_registered_database(&registrations, "a", "127.0.0.1", "BSP").is_ok());
        assert!(require_registered_database(&registrations, "b", "remote", "bsp").is_ok());
        assert!(require_registered_database(&registrations, "a", "other", "bsp").is_err());
        assert!(require_registered_database(&registrations, "a", "localhost", "missing").is_err());

        let wrong_dbms = parse_rac_blocks(
            "infobase : a\ndbms : PostgreSQL\ndb-server : localhost\ndb-name : bsp\n",
        );
        assert!(require_registered_database(&wrong_dbms, "a", "localhost", "bsp").is_err());
    }
}
