//! Product creator: fresh private registry, retained original process handles
//! and ephemeral password-only administration. There is no endpoint-adoption
//! constructor and no authority-file reader.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::child::{CensusIdentity, KernelProcess, OriginalChild, ordinary};
use super::{Journal, LifetimeBinding, ManagedWorker, Observation, OwnedRuntime, ProcessIdentity};
#[cfg(windows)]
use super::{child::system_directory, quarantine};
#[cfg(windows)]
use crate::mssql_platform_profile::ManagedPhysicalRegistration;
use crate::mssql_platform_profile::{
    ManagedRacReadAuth, ManagedRegistrationEvidence, MssqlNativePlatformProfile,
};

mod authentication;
#[cfg(test)]
mod census_observer_tests;
#[cfg(windows)]
mod infobase_com;
mod inventory;
#[cfg(windows)]
mod listeners;
mod observer;
use authentication::{
    Action as AdminAction, Credentials as AdminCredentials, Family as AdminFamily,
};

// Input descriptor only: cloning never copies a runtime, process or journal owner.
#[derive(Clone)]
#[doc(hidden)]
pub struct CreatorOptions {
    pub parent: PathBuf,
    pub platform_bin: PathBuf,
    pub powershell: PathBuf,
    pub agent_port: u16,
    pub cluster_port: u16,
    pub ras_port: u16,
    pub worker_first: u16,
    pub worker_last: u16,
    pub database_server: String,
    pub database: String,
    pub database_user: String,
    pub database_password: String,
    pub infobase_user: String,
    pub infobase_password: String,
    pub timeout: Duration,
}

#[derive(Clone)]
struct Tool {
    path: PathBuf,
    digest: String,
    // Windows denies executable writes/deletion while this lifetime is held.
    _original: Arc<fs::File>,
}

const STARTUP_IMAGES: [&str; 5] = [
    "ragent.exe",
    "ras.exe",
    "rmngr.exe",
    "rphost.exe",
    "dbda.exe",
];
#[cfg(windows)]
const THIN_OBSERVER_IMAGE: &str = "1cv8c.exe";

fn require_measured_2342_image(name: &str, digest: &str) -> Result<()> {
    let expected = match name {
        "rac.exe" => "EE7288366464F80DB42E01A3688240485F04725BE82F8A026FA9E735E8D731C8",
        "ragent.exe" => "4727F6FBCD34D7B7642EAF1DD28D122EAD518D862B193F1CE675F406DF55C590",
        "ras.exe" => "319E0C46A0C67187998FE02105A86408FF4241C791D36C9D9BC5DB223021E5D5",
        "rmngr.exe" => "EA59F74C5B891FEB84066332FF7269C89DA64445D0E38C1D17E2BB941C607D50",
        "rphost.exe" => "2261FFC9E2D46EB35D903E596B8077A504CE494FD84F1EEB4F1BCB3A00660546",
        "dbda.exe" => "5DF875593829B6F674CDB0B6042C537FA3588F78F7B6DAC695560ED025D9E267",
        "comcntr.dll" => "5CA7D51DABA0F250F27CA3623527DB3555FD23D86C5C50EA9AEF260255E487D9",
        #[cfg(windows)]
        THIN_OBSERVER_IMAGE => "0261917E24B8C3C0E53CF075356E27D2192125F72E4275BFCDFB3D75DEC6CA21",
        _ => bail!("unrecognized managed 2342 executable"),
    };
    if expected != digest {
        bail!("managed 2342 executable is outside the measured image cohort: {name}");
    }
    Ok(())
}

impl Tool {
    fn pin(path: PathBuf) -> Result<Self> {
        ordinary(&path)?;
        let mut open = fs::OpenOptions::new();
        open.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            open.share_mode(1); // FILE_SHARE_READ only
        }
        let original = Arc::new(open.open(&path)?);
        let digest = tool_digest(&path)?;
        Ok(Self {
            path,
            digest,
            _original: original,
        })
    }
    fn check(&self) -> Result<()> {
        ordinary(&self.path)?;
        if tool_digest(&self.path)? != self.digest {
            bail!("managed executable drift");
        }
        Ok(())
    }
}

fn tool_digest(path: &Path) -> Result<String> {
    let file = fs::File::open(path)?;
    let expected = file.metadata()?.len();
    if expected == 0 || expected > 256 * 1024 * 1024 {
        bail!("managed executable byte bound");
    }
    let mut bytes = Vec::new();
    file.take(expected + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != expected {
        bail!("managed executable opened size drift");
    }
    Ok(format!("{:X}", Sha256::digest(&bytes)))
}

#[cfg(windows)]
fn system_console_image() -> Result<PathBuf> {
    let path = system_directory()?.join("conhost.exe");
    ordinary(&path)?;
    Ok(path)
}

#[cfg(not(windows))]
fn system_console_image() -> Result<PathBuf> {
    bail!("Windows lifecycle console authority unavailable")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ForeignProcessFact {
    pid: u32,
    parent: u32,
    birth_filetime: Option<u64>,
    executable_present: bool,
    executable_path_sha256: Option<String>,
    command_present: bool,
    command_sha256: Option<String>,
    private_root_marker: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CensusObserverRow {
    identity: CensusIdentity,
}

/// Index is selected before dispatch, never taken from the response. Pending
/// and proved records stay with the same collector through every refusal.
struct CensusObserverRecord {
    original_index: usize,
    row: Option<CensusIdentity>,
    bound: Option<ProcessIdentity>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShutdownCensus {
    observer: CensusObserverRow,
    owned: Vec<CensusIdentity>,
    foreign: Vec<ForeignProcessFact>,
    listeners: Vec<Listener>,
}

type OwnedCensusPair = (Vec<CensusIdentity>, Vec<CensusIdentity>);

#[cfg(windows)]
struct BracketCensus {
    census: ShutdownCensus,
    helpers: listeners::HelperSnapshot,
}

#[cfg(windows)]
impl BracketCensus {
    fn into_worker_rows(self, transient: &BTreeSet<u32>) -> Vec<CensusIdentity> {
        // Worker continuity does not depend on a proved auxiliary leaf.
        // Keep the entire ancestry of any helper with children.
        let parents: BTreeSet<_> = self.census.owned.iter().map(|row| row.parent).collect();
        self.census
            .owned
            .into_iter()
            .filter(|row| {
                parents.contains(&row.pid)
                    || (!transient.contains(&row.pid) && !self.helpers.is_original_helper(row))
            })
            .collect()
    }
}

fn require_census_observer(
    census: &ShutdownCensus,
    seeds: &BTreeSet<u32>,
    bound: &ProcessIdentity,
) -> Result<()> {
    let row = &census.observer.identity;
    if row.pid == 0
        || row.birth_filetime == 0
        || !row.executable.is_absolute()
        || row.command.is_empty()
        || row.command.len() > 32768
        || seeds.contains(&row.pid)
        || seeds.contains(&row.parent)
        || census
            .owned
            .iter()
            .any(|other| other.pid == row.pid || other.pid == row.parent || other.parent == row.pid)
        || census.foreign.iter().any(|other| {
            // Windows retains the numeric PPID after a parent exits. A recycled
            // PID cannot make a process born before this census observer its
            // child. CIM truncates to a ten-tick interval.
            other.pid == row.pid
                || (other.parent == row.pid
                    && other
                        .birth_filetime
                        .filter(|&birth| birth != 0)
                        .and_then(|birth| birth.checked_add(9))
                        .is_none_or(|latest| latest >= row.birth_filetime))
        })
        || census
            .listeners
            .iter()
            .any(|listener| listener.pid == row.pid)
    {
        bail!("census observer is not a separate complete original collector");
    }
    require_shutdown_identity(row, bound)
}

fn census_birth_can_follow(child: Option<u64>, parent: Option<u64>) -> bool {
    let child_latest = child
        .filter(|&birth| birth != 0)
        .and_then(|birth| birth.checked_add(9));
    !matches!((child_latest, parent), (Some(child), Some(parent)) if child < parent)
}

fn census_descendant_pids(rows: &[CensusIdentity], mut admitted: BTreeSet<u32>) -> BTreeSet<u32> {
    let births: BTreeMap<_, _> = rows
        .iter()
        .map(|row| (row.pid, row.birth_filetime))
        .collect();
    loop {
        let previous = admitted.len();
        for row in rows {
            if admitted.contains(&row.parent)
                && census_birth_can_follow(
                    Some(row.birth_filetime),
                    births.get(&row.parent).copied(),
                )
            {
                admitted.insert(row.pid);
            }
        }
        if admitted.len() == previous {
            return admitted;
        }
    }
}

fn require_shutdown_census(census: &ShutdownCensus, seeds: &BTreeSet<u32>) -> Result<()> {
    let mut all = BTreeSet::new();
    if census.owned.len() + census.foreign.len() + 1 > 4096 || census.listeners.len() > 512 {
        bail!("bounded shutdown census required");
    }
    for row in &census.owned {
        if !all.insert(row.pid)
            || row.pid == 0
            || row.birth_filetime == 0
            || !row.executable.is_absolute()
            || row.command.is_empty()
            || row.command.len() > 32768
        {
            bail!("complete relevant shutdown identity required");
        }
    }
    let births: BTreeMap<_, _> = census
        .owned
        .iter()
        .map(|row| (row.pid, row.birth_filetime))
        .collect();
    let foreign_child = |row: &ForeignProcessFact| {
        census_birth_can_follow(row.birth_filetime, births.get(&row.parent).copied())
    };
    for row in &census.foreign {
        let digest = |present: bool, value: &Option<String>| match value {
            Some(hash) => {
                present && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
            }
            None => !present,
        };
        if !all.insert(row.pid)
            || row.private_root_marker == Some(true)
            || row.private_root_marker.is_some() != row.command_present
            || !digest(row.command_present, &row.command_sha256)
            || !digest(row.executable_present, &row.executable_path_sha256)
            || seeds.contains(&row.pid)
            || (seeds.contains(&row.parent) && foreign_child(row))
            || (row.pid != 0 && row.birth_filetime == Some(0))
        {
            bail!("foreign observation cannot confer owned authority");
        }
    }
    let owned = census_descendant_pids(&census.owned, seeds.clone());
    if census.owned.iter().any(|row| !owned.contains(&row.pid)) {
        bail!(
            "private root or listener belongs to a process outside the original ancestry; no signal"
        );
    }
    if census
        .foreign
        .iter()
        .any(|row| owned.contains(&row.pid) || (owned.contains(&row.parent) && foreign_child(row)))
    {
        bail!("incomplete owned descendant in the opaque process census; no signal");
    }
    for listener in &census.listeners {
        if !all.contains(&listener.pid) {
            return Err(listener_failure(
                listener,
                SHUTDOWN_LISTENER_PHASE,
                SHUTDOWN_LISTENER_MISSING,
            )
            .into());
        }
        if !owned.contains(&listener.pid) || !census.owned.iter().any(|row| row.pid == listener.pid)
        {
            bail!("listener belongs to a process outside the original ancestry; no signal");
        }
    }
    Ok(())
}

const CENSUS_REFUSAL_EXIT: i32 = 79;
const CENSUS_INCOMPLETE_BIRTH_TAG: &str = "OWNED_INCOMPLETE_BIRTH";

#[derive(Debug, PartialEq, Eq)]
enum CimImage {
    Other,
    Ragent,
    Ras,
    Rmngr,
    Rphost,
    Dbda,
    Conhost,
}

impl CimImage {
    fn label(&self) -> &'static str {
        match self {
            Self::Other => "other",
            Self::Ragent => "ragent",
            Self::Ras => "ras",
            Self::Rmngr => "rmngr",
            Self::Rphost => "rphost",
            Self::Dbda => "dbda",
            Self::Conhost => "conhost",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct IncompleteCimProvenance {
    parent: u32,
    image: CimImage,
    selection: u32,
    kernel: Option<&'static str>,
}

#[derive(Debug, PartialEq, Eq)]
enum CensusCollectorFailure {
    Provider {
        operation: &'static str,
        hresult: i32,
        status: i32,
    },
    Incomplete {
        role: &'static str,
        pid: u32,
        fields: u8,
        birth: Option<u64>,
        provenance: Option<IncompleteCimProvenance>,
    },
    Bounds(&'static str),
    Processing(&'static str),
}

impl std::fmt::Display for CensusCollectorFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Provider {
                operation,
                hresult,
                status,
            } => write!(
                out,
                "census {operation} failed (HRESULT 0x{:08X}, CIM status {status})",
                *hresult as u32
            ),
            Self::Incomplete {
                role,
                pid,
                fields,
                birth: sampled_birth,
                provenance,
            } => {
                let executable = fields & 1 != 0;
                let command = fields & 2 != 0;
                let birth = fields & 4 != 0;
                write!(
                    out,
                    "census {role} PID {pid} incomplete (missing executable={executable}, command={command}, birth={birth})"
                )?;
                if let Some(detail) = provenance {
                    let reasons = [
                        (1, "seed"),
                        (2, "PPID graph"),
                        (4, "root marker"),
                        (8, "listener"),
                    ]
                    .into_iter()
                    .filter_map(|(bit, name)| (detail.selection & bit != 0).then_some(name))
                    .collect::<Vec<_>>()
                    .join("+");
                    write!(
                        out,
                        "; parent={} CIM image={} birth FILETIME={} selection={} kernel={}",
                        detail.parent,
                        detail.image.label(),
                        sampled_birth.unwrap_or(0),
                        reasons,
                        detail.kernel.unwrap_or("not sampled")
                    )?;
                }
                Ok(())
            }
            Self::Bounds(bound) => write!(out, "census {bound} bound exceeded"),
            Self::Processing(operation) => write!(out, "census {operation} failed"),
        }
    }
}

impl std::error::Error for CensusCollectorFailure {}

fn is_cim_snapshot_failure(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<CensusCollectorFailure>(),
        Some(CensusCollectorFailure::Provider {
            operation: "Win32_Process CIM query",
            ..
        })
    )
}

fn incomplete_selected_birth(error: &anyhow::Error) -> Option<(u32, u64)> {
    match error.downcast_ref::<CensusCollectorFailure>()? {
        CensusCollectorFailure::Incomplete {
            pid,
            birth: Some(birth),
            ..
        } => Some((*pid, *birth)),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CensusPurpose {
    Standalone,
    ColdShutdown,
    StartupBracket,
    #[cfg(windows)]
    AuthenticatedBracket,
    AuthenticatedRead,
}

impl CensusPurpose {
    fn is_bracketed(self) -> bool {
        match self {
            Self::StartupBracket => true,
            #[cfg(windows)]
            Self::AuthenticatedBracket => true,
            _ => false,
        }
    }
}

fn is_measured_postauth_cim_refusal(failure: &CensusCollectorFailure) -> bool {
    matches!(
        failure,
        CensusCollectorFailure::Provider {
            operation: "Win32_Process CIM query",
            hresult,
            status: 1,
        } if *hresult as u32 == 0x80131500
    )
}

fn is_measured_postauth_cim_failure(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<CensusCollectorFailure>()
        .is_some_and(is_measured_postauth_cim_refusal)
}

fn is_incomplete_shutdown_helper(failure: &CensusCollectorFailure) -> bool {
    matches!(
        failure,
        CensusCollectorFailure::Incomplete {
            role: "selected process",
            fields: 1..=3,
            birth: Some(_),
            provenance: Some(IncompleteCimProvenance {
                image: CimImage::Dbda,
                selection: 2,
                ..
            }),
            ..
        }
    )
}

#[cfg(any(windows, test))]
fn root_marked_shutdown_helper(failure: &CensusCollectorFailure) -> Option<(u32, u64)> {
    match failure {
        CensusCollectorFailure::Incomplete {
            role: "selected process",
            pid,
            fields: 1,
            birth: Some(birth),
            provenance:
                Some(IncompleteCimProvenance {
                    image: CimImage::Dbda,
                    selection: 6,
                    ..
                }),
        } => Some((*pid, *birth)),
        _ => None,
    }
}

fn completed_census_refusal(
    original: &mut OriginalChild,
    recognized: impl Fn(&CensusCollectorFailure) -> bool,
) -> bool {
    original.require_command_current().is_ok()
        && original.direct_exit_proved()
        && original.terminal_raw().is_ok_and(|(exit, stdout, stderr)| {
            exit == CENSUS_REFUSAL_EXIT
                && stderr.is_empty()
                && census_refusal_token(stdout)
                    .as_ref()
                    .is_some_and(recognized)
        })
}

fn is_retained_shutdown_helper_refusal(
    failure: &CensusCollectorFailure,
    handles: &BTreeMap<u32, KernelProcess>,
    agent: u32,
    platform: &Path,
    protected: bool,
) -> bool {
    let CensusCollectorFailure::Incomplete {
        role: "selected process",
        pid,
        fields: 1..=3,
        birth: Some(birth),
        provenance:
            Some(IncompleteCimProvenance {
                image: CimImage::Dbda,
                selection,
                parent,
                ..
            }),
    } = failure
    else {
        return false;
    };
    let root_marked = matches!(
        failure,
        CensusCollectorFailure::Incomplete { fields: 1, .. }
    ) && matches!(*selection, 5 | 6);
    (*selection == 1 || (protected && root_marked))
        && *parent == agent
        && handles.get(pid).is_some_and(|handle| {
            let identity = &handle.identity;
            identity.parent == agent
                && (*birth..=birth.saturating_add(9)).contains(&identity.birth_100ns)
                && identity
                    .executable
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&platform.join("dbda.exe").to_string_lossy())
        })
}

fn retry_postauth_cim_attestation<T>(
    deadline: Instant,
    mut read: impl FnMut() -> (Result<T>, bool),
) -> Result<T> {
    super::child::require_deadline(deadline)?;
    let (result, failed) = read();
    let (result, failed) = match result {
        Err(error) if !failed && is_measured_postauth_cim_failure(&error) => {
            // Discard the whole partial observation. Only one fresh read is
            // allowed and it shares the original attestation deadline.
            super::child::require_deadline(deadline)?;
            read()
        }
        result => (result, failed),
    };
    super::child::require_deadline(deadline)?;
    if failed && result.is_ok() {
        bail!("managed census authority already unproved");
    }
    result
}

fn census_collector_text(output: (i32, Vec<u8>, Vec<u8>)) -> Result<String> {
    let (exit, out, err) = &output;
    if *exit == CENSUS_REFUSAL_EXIT
        && err.is_empty()
        && let Some(failure) = census_refusal_token(out)
    {
        return Err(failure.into());
    }
    super::command::strict_text(output)
}

fn census_refusal_token(bytes: &[u8]) -> Option<CensusCollectorFailure> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))?;
    let fields = text.split(' ').collect::<Vec<_>>();
    let ["IBCMD_CENSUS_V1", tag, a, b, extra @ ..] = fields.as_slice() else {
        return None;
    };
    let parse_i32 = |value: &str| value.parse::<i32>().ok().filter(|n| n.to_string() == value);
    let provider = |operation| {
        Some(CensusCollectorFailure::Provider {
            operation,
            hresult: parse_i32(a)?,
            status: parse_i32(b)?,
        })
    };
    let incomplete = |role| {
        let pid = a
            .parse::<u32>()
            .ok()
            .filter(|pid| *pid != 0 && pid.to_string() == *a)?;
        let fields = b
            .parse::<u8>()
            .ok()
            .filter(|fields| (1..=7).contains(fields) && fields.to_string() == *b)?;
        Some(CensusCollectorFailure::Incomplete {
            role,
            pid,
            fields,
            birth: None,
            provenance: None,
        })
    };
    let extended = if let [birth, parent, image, selection] = extra {
        let canonical = |field: &str| field.parse::<u32>().ok().filter(|v| v.to_string() == field);
        let image = match canonical(image)? {
            0 => CimImage::Other,
            1 => CimImage::Ragent,
            2 => CimImage::Ras,
            3 => CimImage::Rmngr,
            4 => CimImage::Rphost,
            5 => CimImage::Dbda,
            6 => CimImage::Conhost,
            _ => return None,
        };
        let selection = canonical(selection)?;
        if !(1..=15).contains(&selection) {
            return None;
        }
        Some((
            *birth,
            IncompleteCimProvenance {
                parent: canonical(parent)?,
                image,
                selection,
                kernel: None,
            },
        ))
    } else {
        None
    };
    let value = match extra {
        [value] => Some(*value),
        _ => extended.as_ref().map(|(value, _)| *value),
    };
    if let Some(value) = value
        && *tag == CENSUS_INCOMPLETE_BIRTH_TAG
        && let Ok(birth) = value.parse::<u64>()
        && birth != 0
        && birth.to_string() == value
        && let Ok(missing) = b.parse::<u8>()
        && missing & 4 == 0
    {
        let mut failure = incomplete("selected process")?;
        if let CensusCollectorFailure::Incomplete {
            birth: original_birth,
            provenance,
            ..
        } = &mut failure
        {
            *original_birth = Some(birth);
            *provenance = extended.map(|(_, detail)| detail);
        }
        return Some(failure);
    }
    if !extra.is_empty() {
        return None;
    }
    match *tag {
        "CIM_QUERY" => provider("Win32_Process CIM query"),
        "TCP_QUERY" => provider("TCP listener query"),
        "OWNED_INCOMPLETE" => incomplete("selected process"),
        "OBSERVER_INCOMPLETE" => incomplete("observer"),
        "PROCESS_BOUND" if *a == "0" && *b == "0" => {
            Some(CensusCollectorFailure::Bounds("process count"))
        }
        "TCP_BOUND" if *a == "0" && *b == "0" => {
            Some(CensusCollectorFailure::Bounds("listener count"))
        }
        "FIELD_BOUND" if *a == "0" && *b == "0" => {
            Some(CensusCollectorFailure::Bounds("process field"))
        }
        "OBSERVER_MISSING" if *a == "0" && *b == "0" => Some(CensusCollectorFailure::Processing(
            "original observer presence",
        )),
        "OBSERVER_DUPLICATE" if *a == "0" && *b == "0" => Some(CensusCollectorFailure::Processing(
            "original observer singleton",
        )),
        "PROCESSING" if *a == "0" && *b == "0" => Some(CensusCollectorFailure::Processing(
            "process projection or serialization",
        )),
        _ => None,
    }
}

fn shutdown_census_script(
    root: &str,
    seeds: &str,
    ports: &str,
    native_tcp: bool,
    startup_image_lookup: bool,
) -> String {
    let (processes, listeners) = if native_tcp {
        (
            "Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,CreationDate,ExecutablePath,CommandLine,Name -OperationTimeoutSec 10",
            "@()",
        )
    } else {
        (
            "Get-CimInstance Win32_Process -OperationTimeoutSec 10",
            "@(Get-NetTCPConnection -State Listen -ErrorAction Stop | Where-Object {$_.LocalPort -in @(__PORTS__)} | Select-Object -First 513)",
        )
    };
    r#"$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
function StopCensus([string]$tag,$a=0,$b=0,$birth=$null,$parent=0,$image=0,$selection=0) {
 $suffix=if($null -ne $birth){" $birth $parent $image $selection"}else{''}
 [Console]::Out.WriteLine("IBCMD_CENSUS_V1 $tag $a $b$suffix")
 exit 79
}
function ProviderFailure([string]$tag,$record) {
 $e=$record.Exception
 $cim=0
 if($e -is [Microsoft.Management.Infrastructure.CimException]){$cim=[int]$e.StatusCode}
 StopCensus $tag ([int]$e.HResult) $cim
}
try {
 try {$all=@(__PROCESS_QUERY__ | Select-Object -First 4097)} catch {ProviderFailure 'CIM_QUERY' $_}
 if($all.Count -gt 4096){StopCensus 'PROCESS_BOUND'}
try {$listeners=__LISTENER_QUERY__} catch {ProviderFailure 'TCP_QUERY' $_}
if($listeners.Count -gt 512){StopCensus 'TCP_BOUND'}
$ids=[Collections.Generic.HashSet[uint32]]::new(); foreach($id in @(__SEEDS__)){[void]$ids.Add([uint32]$id)}
$byPid=@{}
foreach($p in $all){
 $id=[uint32]$p.ProcessId
 if($byPid.ContainsKey($id)){StopCensus 'PROCESSING'}
 $byPid[$id]=$p
}
do{
 $n=$ids.Count
 foreach($p in $all){
  $ppid=[uint32]$p.ParentProcessId
  if(!$ids.Contains($ppid)){continue}
  $parent=$byPid[$ppid]
  if($parent -and $p.CreationDate -and $parent.CreationDate -and
     ($p.CreationDate.ToFileTimeUtc()+9) -lt $parent.CreationDate.ToFileTimeUtc()){continue}
  [void]$ids.Add([uint32]$p.ProcessId)
 }
}while($n -ne $ids.Count)
$sha=[Security.Cryptography.SHA256]::Create()
function TextDigest([string]$value){[BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($value))).Replace('-','')}
$owned=@();$foreign=@();$observer=$null
foreach($p in $all){
 if(($p.CommandLine -and $p.CommandLine.Length -gt 32768) -or ($p.ExecutablePath -and $p.ExecutablePath.Length -gt 32768)){StopCensus 'FIELD_BOUND'}
 $marker=if($p.CommandLine){$p.CommandLine.IndexOf('__ROOT__',[StringComparison]::OrdinalIgnoreCase) -ge 0}else{$null}
 $inGraph=$ids.Contains([uint32]$p.ProcessId)
 $bySocket=@($listeners|Where-Object{$_.OwningProcess -eq $p.ProcessId}).Count -gt 0
 $selected=$inGraph -or $marker -eq $true -or $bySocket
 $missing=0
 if(!$p.ExecutablePath){$missing=$missing -bor 1}
 if(!$p.CommandLine){$missing=$missing -bor 2}
 if(!$p.CreationDate){$missing=$missing -bor 4}
  if([uint32]$p.ProcessId -eq [uint32]$PID){
   if($observer){StopCensus 'OBSERVER_DUPLICATE'}
   if($missing){StopCensus 'OBSERVER_INCOMPLETE' ([uint32]$p.ProcessId) $missing}
   $observer=@{identity=@{pid=[uint32]$p.ProcessId;parent=[uint32]$p.ParentProcessId;birth_filetime=[uint64]$p.CreationDate.ToFileTimeUtc();executable=$p.ExecutablePath;command=$p.CommandLine}}
  }elseif($selected){
  $lookup=(__STARTUP_IMAGE_LOOKUP__ -and $missing -eq 1 -and $inGraph -and $marker -eq $true -and $p.Name -ieq 'dbda.exe')
  if($missing -and !$lookup){
   if(__BRACKETED__ -and $p.CreationDate){
    $nameCode=switch($p.Name){'ragent.exe'{1};'ras.exe'{2};'rmngr.exe'{3};'rphost.exe'{4};'dbda.exe'{5};'conhost.exe'{6};default{0}}
    $fromSeed=[uint32]$p.ProcessId -in @(__SEEDS__)
    # 1 original seed, 2 PPID graph, 4 private root marker, 8 listener.
    $selection=([int]$fromSeed)+2*([int]($inGraph -and !$fromSeed))+4*([int]($marker -eq $true))+8*([int]$bySocket)
    StopCensus 'OWNED_INCOMPLETE_BIRTH' ([uint32]$p.ProcessId) $missing ([uint64]$p.CreationDate.ToFileTimeUtc()) ([uint32]$p.ParentProcessId) $nameCode $selection
   }
   StopCensus 'OWNED_INCOMPLETE' ([uint32]$p.ProcessId) $missing
  }
  $owned+=@{pid=[uint32]$p.ProcessId;parent=[uint32]$p.ParentProcessId;birth_filetime=[uint64]$p.CreationDate.ToFileTimeUtc();executable=[string]$p.ExecutablePath;command=$p.CommandLine}
 }else{
  $foreign+=@{pid=[uint32]$p.ProcessId;parent=[uint32]$p.ParentProcessId;birth_filetime=$(if($p.CreationDate){[uint64]$p.CreationDate.ToFileTimeUtc()}else{$null});executable_present=([bool]$p.ExecutablePath);executable_path_sha256=$(if($p.ExecutablePath){TextDigest $p.ExecutablePath}else{$null});command_present=([bool]$p.CommandLine);command_sha256=$(if($p.CommandLine){TextDigest $p.CommandLine}else{$null});private_root_marker=$marker}
 }
}
$sha.Dispose()
$ls=@($listeners|ForEach-Object{@{port=[uint16]$_.LocalPort;pid=[uint32]$_.OwningProcess}})
if(!$observer){StopCensus 'OBSERVER_MISSING'}
ConvertTo-Json -InputObject @{observer=$observer;owned=$owned;foreign=$foreign;listeners=$ls} -Depth 5 -Compress
}catch{StopCensus 'PROCESSING'}"#
    .replace("__BRACKETED__", if native_tcp { "$true" } else { "$false" })
    .replace("__STARTUP_IMAGE_LOOKUP__", if startup_image_lookup { "$true" } else { "$false" })
    .replace("__PROCESS_QUERY__", processes)
    .replace("__LISTENER_QUERY__", listeners)
    .replace("__ROOT__", root).replace("__SEEDS__", seeds).replace("__PORTS__", ports)
}

/// Even failed creation returns its original children/journal. The caller
/// cannot silently discard uncertain ownership or restart a second attempt.
#[doc(hidden)]
// The ready worker is moved, never copied; boxing it would change the
// command glue that matches on it.
#[allow(clippy::large_enum_variant)]
pub enum Creation {
    Ready(ManagedWorker<NativeRuntime>),
    Retained {
        runtime: NativeRuntime,
        journal: Journal,
        diagnostic: String,
    },
}

#[doc(hidden)]
pub struct NativeRuntime {
    thin_observer: Option<observer::ThinObserver>,
    profile: MssqlNativePlatformProfile,
    options: CreatorOptions,
    rac: Tool,
    pwsh: Tool,
    agent: Option<OriginalChild>,
    ras: Option<OriginalChild>,
    collectors: Vec<OriginalChild>,
    census_observers: Vec<CensusObserverRecord>,
    binding: LifetimeBinding,
    administrator: String,
    password: String,
    barrier_filetime: u64,
    admitted_load: BTreeSet<Uuid>,
    workers: BTreeMap<Uuid, KernelProcess>,
    failed: bool,
    authenticated_boundary: bool,
    startup_deadline: Option<Instant>,
    operation_phase_deadline: Option<Instant>,
    anchor_tools: Vec<Tool>,
    console_tool: Tool,
    shutdown_handles: BTreeMap<u32, KernelProcess>,
    cold: bool,
    #[cfg(windows)]
    protected: Option<ProtectedStartup>,
}

enum RegistrationRead {
    Rac(String),
    #[cfg(windows)]
    WorkingProcess(ManagedPhysicalRegistration),
}

#[cfg(windows)]
struct ProtectedStartup {
    job: quarantine::BootstrapJob,
    network: quarantine::NetworkGate,
    _root: fs::File,
    early_worker: Option<KernelProcess>,
    thin_client: Option<Tool>,
    connector: Tool,
    caller: Tool,
    pending_com: Option<infobase_com::Call>,
}

#[doc(hidden)]
pub fn create(profile: MssqlNativePlatformProfile, options: CreatorOptions) -> Result<Creation> {
    let budget = options.timeout;
    create_with_startup_budget(profile, options, budget)
}

#[doc(hidden)]
pub fn create_with_startup_budget(
    profile: MssqlNativePlatformProfile,
    options: CreatorOptions,
    startup_budget: Duration,
) -> Result<Creation> {
    let started = Instant::now();
    #[cfg(windows)]
    let mut options = options;
    if !cfg!(windows)
        || startup_budget.is_zero()
        || startup_budget > Duration::from_secs(900)
        || options.timeout.is_zero()
        || options.timeout > Duration::from_secs(120)
        || options.worker_first == 0
        || options.worker_first > options.worker_last
        || options.worker_last - options.worker_first > 127
        || options.database.is_empty()
        || options.database_server.is_empty()
    {
        bail!("managed creator platform, deadline or target invalid");
    }
    let deadline = started
        .checked_add(startup_budget)
        .context("startup deadline overflow")?;
    let protected_profile = match profile {
        MssqlNativePlatformProfile::Platform8_3_27_2214 => false,
        MssqlNativePlatformProfile::Platform8_3_27_2342 => true,
        _ => bail!("unsupported managed startup platform profile"),
    };
    #[cfg(windows)]
    if protected_profile {
        if !cfg!(target_arch = "x86_64") {
            bail!("managed 2342 requires the measured x64 Windows host");
        }
        let platform = quarantine::installed_vendor_bin()?;
        let shell = system_directory()?
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        for (requested, installed) in [
            (&options.platform_bin, &platform),
            (&options.powershell, &shell),
        ] {
            ordinary(requested)?;
            ordinary(installed)?;
            if !fs::canonicalize(requested)?
                .as_os_str()
                .eq_ignore_ascii_case(fs::canonicalize(installed)?.as_os_str())
            {
                bail!(
                    "protected managed 2342 requires the machine platform and Windows PowerShell installations"
                );
            }
        }
        options.platform_bin = platform;
        options.powershell = shell;
    }
    let ports = [options.agent_port, options.cluster_port, options.ras_port];
    if ports.contains(&0)
        || BTreeSet::from(ports).len() != 3
        || ports
            .iter()
            .any(|p| (options.worker_first..=options.worker_last).contains(p))
    {
        bail!("managed private port families must be disjoint");
    }
    ordinary(&options.parent)?;
    let rac = Tool::pin(options.platform_bin.join("rac.exe"))?;
    let anchor_tools = STARTUP_IMAGES
        .into_iter()
        .map(|name| Tool::pin(options.platform_bin.join(name)))
        .collect::<Result<Vec<_>>>()?;
    if protected_profile {
        for (name, tool) in
            std::iter::once(("rac.exe", &rac)).chain(STARTUP_IMAGES.into_iter().zip(&anchor_tools))
        {
            require_measured_2342_image(name, &tool.digest)?;
        }
    }
    let pwsh = Tool::pin(options.powershell.clone())?;
    let console_tool = Tool::pin(system_console_image()?)?;
    let nonce = Uuid::new_v4();
    let root = options.parent.join(format!("managed-{nonce}"));
    super::child::require_deadline(deadline)?;
    // No caller may provide a previously existing lifetime root.
    #[cfg(windows)]
    let protected = if protected_profile {
        let job = quarantine::BootstrapJob::new()?;
        let connector = Tool::pin(options.platform_bin.join("comcntr.dll"))?;
        require_measured_2342_image("comcntr.dll", &connector.digest)?;
        let caller = Tool::pin(std::env::current_exe()?)?;
        let thin_client_path = options.platform_bin.join(THIN_OBSERVER_IMAGE);
        let thin_client = thin_client_path
            .try_exists()?
            .then(|| Tool::pin(thin_client_path))
            .transpose()?;
        if let Some(client) = &thin_client {
            require_measured_2342_image(THIN_OBSERVER_IMAGE, &client.digest)?;
        }
        let images = std::iter::once(rac.path.as_path())
            .chain(anchor_tools.iter().map(|tool| tool.path.as_path()))
            .collect::<Vec<_>>();
        let all_ports = ports
            .into_iter()
            .chain(options.worker_first..=options.worker_last);
        let reservation = quarantine::reserve_tcp_ports(all_ports.clone())?;
        let network = quarantine::NetworkGate::new(all_ports.clone(), &images)?;
        network.verify_denies_unlisted(all_ports, deadline)?;
        super::child::require_deadline(deadline)?;
        let root_handle = quarantine::create_protected_registry_root(&root)?;
        drop(reservation);
        Some(ProtectedStartup {
            job,
            network,
            _root: root_handle,
            early_worker: None,
            thin_client,
            connector,
            caller,
            pending_com: None,
        })
    } else {
        fs::create_dir(&root)?;
        None
    };
    #[cfg(not(windows))]
    fs::create_dir(&root)?;
    ordinary(&root)?;
    fs::create_dir(root.join("srvinfo"))?;
    if protected_profile {
        fs::create_dir(root.join("tmp"))?;
    }
    let journal = Journal::create(&root.join("lifetime.jsonl"), nonce)?;
    let empty_identity = ProcessIdentity {
        pid: 0,
        parent: 0,
        birth_100ns: 0,
        executable: PathBuf::new(),
        command_sha256: String::new(),
    };
    let binding = LifetimeBinding {
        nonce,
        root,
        cluster: Uuid::nil(),
        infobase: Uuid::nil(),
        database: options.database.clone(),
        agent: empty_identity.clone(),
        ras: empty_identity,
    };
    let mut runtime = NativeRuntime {
        thin_observer: None,
        profile,
        options,
        rac,
        pwsh,
        agent: None,
        ras: None,
        collectors: Vec::new(),
        census_observers: Vec::new(),
        binding,
        administrator: format!("ibcmd_{nonce}"),
        password: format!("{}{}", Uuid::new_v4(), Uuid::new_v4()),
        barrier_filetime: 0,
        admitted_load: BTreeSet::new(),
        workers: BTreeMap::new(),
        failed: false,
        authenticated_boundary: false,
        startup_deadline: Some(deadline),
        operation_phase_deadline: None,
        anchor_tools,
        console_tool,
        shutdown_handles: BTreeMap::new(),
        cold: false,
        #[cfg(windows)]
        protected,
    };
    let mut journal = journal;
    let result = (|| -> Result<()> {
        runtime.bootstrap(&mut journal, deadline)?;
        let o = runtime.observe()?;
        if o.binding != runtime.binding
            || !o.registrations.is_empty()
            || !o.loaded.is_empty()
            || !runtime.exact_startup_worker(o.worker.as_ref())
            || !o.password_only_admins_exact
            || !o.authenticated_inventory_exact
            || !o.lease_original_handle_exact
            || o.unknown_administration
        {
            bail!("fresh managed authority barrier drift");
        }
        if let Some((worker, identity)) = o.worker {
            journal.append(
                "protected_default_worker_confirmed",
                (worker.to_string(), identity),
            )?;
        }
        journal.append("creator_barrier", runtime.binding.nonce.to_string())?;
        runtime.startup_remaining()?;
        runtime.startup_deadline = None;
        Ok(())
    })();
    match result {
        Ok(()) => {
            let binding = runtime.binding.clone();
            Ok(Creation::Ready(ManagedWorker {
                runtime,
                binding,
                journal,
                ever_loaded: BTreeSet::new(),
                registered: false,
                admitted_worker: None,
                tainted: false,
                stopped: false,
            }))
        }
        Err(error) => {
            runtime.failed = true;
            Ok(Creation::Retained {
                runtime,
                journal,
                diagnostic: creator_diagnostic(&error),
            })
        }
    }
}

fn listener_diagnostic(error: &anyhow::Error) -> Option<String> {
    let listener = error.downcast_ref::<ListenerFailure>()?;
    let mut diagnostic = listener.to_string();
    if let Some(code) = error
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::raw_os_error)
    {
        diagnostic.push_str(&format!(" (Win32 code {code})"));
    }
    Some(diagnostic)
}

/// Classify a retained owner failure without rendering its error chain.
#[doc(hidden)]
pub fn retained_diagnostic(error: &anyhow::Error) -> Option<String> {
    if let Some(listener) = listener_diagnostic(error) {
        return Some(listener);
    }
    if let Some(census) = error.downcast_ref::<CensusCollectorFailure>() {
        return Some(census.to_string());
    }
    if let Some(binding) = error.downcast_ref::<ShutdownHandleBinding>() {
        return Some(binding.to_string());
    }
    #[cfg(windows)]
    if let Some(com) = error.downcast_ref::<infobase_com::ComStatus>() {
        return Some(com.to_string());
    }
    const DEADLINE_LABELS: &[&str] = &[
        "managed child deadline; no signal sent",
        "managed startup deadline expired; no admission or next command",
        "infobase phase deadline expired; no late confirmation",
        "infobase administrative deadline",
        "original infobase COM thread did not exit",
        "managed thin observer deadline exceeded",
        "owned shutdown deadline before pipe proof",
    ];
    const STAGE_LABELS: &[(&str, &str)] = &[
        ("managed registration preflight", "registration preflight"),
        (
            "original managed registration COM command",
            "registration COM",
        ),
        (
            "managed registration confirmation after the original COM response",
            "registration confirmation",
        ),
        ("managed infobase read preflight", "infobase read preflight"),
        (
            "original managed infobase read COM command",
            "infobase read COM",
        ),
        (
            "managed infobase read confirmation",
            "infobase read confirmation",
        ),
        (
            "owned infobase worker changed during administrative read",
            "infobase read worker identity",
        ),
        ("original COM read response shape", "infobase COM receipt"),
        (
            "managed infobase authenticated physical readback",
            "infobase physical target readback",
        ),
        ("managed load target drift", "load target identity"),
        (
            "managed load post-authentication census",
            "load post-authentication census",
        ),
        (
            "managed load post-authentication target inventory",
            "load post-authentication target inventory",
        ),
        (
            "managed load thin-client authority",
            "load thin-client authority",
        ),
        ("managed load thin-client image", "load thin-client image"),
        (
            "managed load thin-client admission",
            "load thin-client admission",
        ),
        ("owned shutdown attestation", "cold attestation"),
        (
            "owned shutdown endpoint attestation",
            "cold endpoint attestation",
        ),
        ("owned shutdown graph census", "cold graph census"),
        ("owned shutdown graph identity", "cold graph identity"),
        ("owned shutdown target inventory", "cold target inventory"),
        ("owned shutdown descendant handle", "cold descendant handle"),
        ("owned shutdown membership", "cold membership"),
        (
            "owned shutdown before-signal census",
            "cold before-signal census",
        ),
        ("owned shutdown anchor stop", "cold anchor stop"),
        ("owned shutdown descendant stop", "cold descendant stop"),
        ("owned shutdown pipe proof", "cold pipe proof"),
        ("owned shutdown terminal proof", "cold terminal proof"),
        ("owned shutdown network close", "cold network close"),
    ];
    let mut stage = None;
    let mut timed_out = false;
    for cause in error.chain() {
        // Inspect exact protocol-owned labels, and return only fixed wording.
        // Display text from arbitrary contexts is never returned.
        let label = cause.to_string();
        timed_out |= DEADLINE_LABELS.contains(&label.as_str())
            || cause
                .downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::TimedOut)
            || cause.downcast_ref::<std::sync::mpsc::RecvTimeoutError>()
                == Some(&std::sync::mpsc::RecvTimeoutError::Timeout);
        stage = stage.or_else(|| {
            STAGE_LABELS
                .iter()
                .find_map(|&(internal, public)| (label == internal).then_some(public))
        });
    }
    match (stage, timed_out) {
        (Some(stage), true) => Some(format!("{stage} deadline exceeded")),
        (Some(stage), false) => Some(format!("{stage} unproved")),
        (None, true) => Some("managed deadline exceeded".into()),
        (None, false) => None,
    }
}

fn creator_diagnostic(error: &anyhow::Error) -> String {
    // A native command may handle credentials. Only program literals and
    // numeric OS error codes are suitable for the public error stream.
    if let Some(listener) = listener_diagnostic(error) {
        return listener;
    }
    if let Some(census) = error.downcast_ref::<CensusCollectorFailure>() {
        return census.to_string();
    }
    if let Some(message) = error.downcast_ref::<&'static str>() {
        return (*message).to_owned();
    }
    if let Some(code) = error
        .downcast_ref::<std::io::Error>()
        .and_then(|e| e.raw_os_error())
    {
        return format!("OS error {code}");
    }
    "native creation failed".into()
}

type WorkingProcess = (Uuid, ProcessIdentity);
type RacWorker = (Uuid, u32);

struct WorkerObservation {
    observation: Observation,
    workers: Vec<WorkingProcess>,
    stable_census: bool,
    #[cfg(windows)]
    registration_rows: Vec<BTreeMap<String, String>>,
    #[cfg(windows)]
    sole_worker_port: Option<u16>,
}

impl NativeRuntime {
    fn observe_workers(&mut self, retiring: Option<&WorkingProcess>) -> Result<WorkerObservation> {
        self.rac.check()?;
        self.pwsh.check()?;
        self.require_admins()?;
        if !self.authenticated_boundary {
            bail!("managed administration boundary is not independently proved");
        }
        let cluster = self.binding.cluster;
        let args = |what: &str| {
            vec![
                what.to_owned(),
                "list".into(),
                format!("--cluster={cluster}"),
            ]
        };
        // Bracket the transition RAC list with the two owned process censuses.
        // A newly listed worker can then be bound to the second census.
        let (first, transition_processes, second) = if retiring.is_some() {
            let first = self.transition_observation_census()?;
            let processes = parse_rac_workers(&self.rac(args("process"), false, true)?)?;
            let second = self.transition_observation_census()?;
            (first, Some(processes), second)
        } else {
            let (first, second) = self.worker_observation_censuses()?;
            (first, None, second)
        };
        for (anchor, expected) in [
            (&mut self.agent, &self.binding.agent),
            (&mut self.ras, &self.binding.ras),
        ] {
            let anchor = anchor.as_mut().context("original managed anchor absent")?;
            if !anchor.alive()? {
                bail!("original managed anchor exited");
            }
            for rows in [&first, &second] {
                let row = rows
                    .iter()
                    .find(|p| p.pid == anchor.pid())
                    .context("original anchor census missing")?;
                if &anchor.bind_census(row)? != expected {
                    bail!("managed anchor identity drift");
                }
            }
        }
        let owned_first = self.descendants(&first)?;
        let owned = self.descendants(&second)?;
        let retiring_handle = retiring
            .map(|(id, identity)| {
                let handle = self
                    .workers
                    .get(id)
                    .context("original managed worker handle absent")?;
                if &handle.identity != identity {
                    bail!("original managed worker handle identity drift");
                }
                Ok(handle)
            })
            .transpose()?;
        let mut stable_census = true;
        for old in &owned_first {
            if !owned.iter().any(|current| current.pid == old.pid) {
                let handle = retiring_handle
                    .filter(|handle| handle.identity.pid == old.pid)
                    .context("managed ancestry changed during observation")?;
                handle.require_census_identity(old)?;
                if !handle.has_exited()? {
                    bail!("original managed worker missing from census but its exit is unproved");
                }
                stable_census = false;
            }
        }
        let mut appeared = None;
        for p in &owned {
            if let Some(old) = owned_first.iter().find(|old| old.pid == p.pid) {
                if old.parent != p.parent
                    || old.birth_filetime != p.birth_filetime
                    || old.executable != p.executable
                    || old.command != p.command
                {
                    bail!("managed ancestry complete identity drift");
                }
            } else {
                let original = retiring.context("managed ancestry process drift")?;
                if p.pid == original.1.pid || appeared.replace(p.pid).is_some() {
                    bail!("managed handoff ancestry process drift is ambiguous");
                }
                stable_census = false;
            }
        }
        let registration_rows = blocks(&self.rac(
            vec![
                "infobase".into(),
                "summary".into(),
                "list".into(),
                format!("--cluster={}", self.binding.cluster),
            ],
            false,
            true,
        )?)?;
        let registrations = registration_rows
            .iter()
            .map(|r| {
                Uuid::parse_str(r.get("infobase").context("registration UUID missing")?)
                    .map_err(Into::into)
            })
            .collect::<Result<BTreeSet<_>>>()?;
        let sessions = blocks(&self.rac(args("session"), false, true)?)?;
        let connections = blocks(&self.rac(args("connection"), false, true)?)?;
        #[cfg(windows)]
        let mut sole_worker_port = None;
        let mut processes = match transition_processes {
            Some(processes) => processes,
            None => {
                let rows = blocks(&self.rac(args("process"), false, true)?)?;
                #[cfg(windows)]
                if let [row] = &rows[..] {
                    sole_worker_port = row.get("port").and_then(|port| port.parse().ok());
                }
                parse_rac_worker_rows(&rows)?
            }
        };
        if let Some(pid) = appeared {
            let (id, original) = retiring.context("original managed worker missing")?;
            processes = attribute_worker_appearance((*id, original.pid), pid, processes, || {
                parse_rac_workers(&self.rac(args("process"), false, true)?)
            })?;
        }
        let max_workers = if retiring.is_some() { 2 } else { 1 };
        if processes.len() > max_workers {
            bail!("managed working process inventory is ambiguous");
        }
        let workers = processes
            .iter()
            .map(|&(id, pid)| -> Result<_> {
                let census = owned.iter().find(|p| p.pid == pid);
                if let Some((original_id, original)) = retiring
                    && id == *original_id
                    && pid == original.pid
                {
                    let handle = self
                        .workers
                        .get(&id)
                        .context("original managed worker handle absent")?;
                    if let Some(row) = census {
                        handle.require_census_identity(row)?;
                    } else if !handle.has_exited()? {
                        bail!("original managed worker absent from census while still alive");
                    }
                    return Ok((id, original.clone()));
                }
                let p = census.context("working process is not owned descendant")?;
                let image = self
                    .anchor_tools
                    .iter()
                    .find(|tool| tool.path == self.options.platform_bin.join("rphost.exe"))
                    .context("original pinned working executable absent")?;
                image.check()?;
                require_working_image(p, &image.path, self.barrier_filetime)?;
                if let Some(handle) = self.workers.get(&id) {
                    handle.require_current(p)?;
                } else {
                    let handle = KernelProcess::bind(p)?;
                    handle.require_current(p)?;
                    self.workers.insert(id, handle);
                }
                let handle = self
                    .workers
                    .get(&id)
                    .context("working handle binding missing")?;
                #[cfg(windows)]
                if let Some(protected) = &self.protected {
                    handle.require_job(&protected.job)?;
                }
                Ok((id, handle.identity.clone()))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut loaded = self.admitted_load.clone();
        inventory::record_loaded(&mut loaded, &sessions, &connections, self.profile, |id| {
            workers.iter().any(|(worker_id, _)| *worker_id == id)
        })?;
        Ok(WorkerObservation {
            observation: Observation {
                binding: self.binding.clone(),
                registrations,
                loaded,
                worker: None,
                password_only_admins_exact: true,
                authenticated_inventory_exact: true,
                lease_original_handle_exact: true,
                unknown_administration: false,
            },
            workers,
            stable_census,
            #[cfg(windows)]
            registration_rows,
            #[cfg(windows)]
            sole_worker_port,
        })
    }
}

impl OwnedRuntime for NativeRuntime {
    fn observe(&mut self) -> Result<Observation> {
        let mut observed = self.observe_workers(None)?;
        observed.observation.worker = observed.workers.pop();
        Ok(observed.observation)
    }

    fn register(&mut self) -> Result<Uuid> {
        #[cfg(windows)]
        if self.protected.is_some() {
            let result = self.register_protected();
            if result.is_err() {
                self.failed = true;
            }
            return result;
        }
        let raw = self.rac(
            vec![
                "infobase".into(),
                "create".into(),
                format!("--cluster={}", self.binding.cluster),
                format!("--name={}", self.binding.database),
                "--dbms=MSSQLServer".into(),
                format!("--db-server={}", self.options.database_server),
                format!("--db-name={}", self.binding.database),
                format!("--db-user={}", self.options.database_user),
                format!("--db-pwd={}", self.options.database_password),
                "--locale=ru_RU".into(),
                "--scheduled-jobs-deny=on".into(),
            ],
            false,
            true,
        )?;
        let rows = blocks(&raw)?;
        if rows.len() != 1 {
            bail!("new managed registration response shape");
        }
        let id = Uuid::parse_str(
            rows[0]
                .get("infobase")
                .context("new registration UUID missing")?,
        )?;
        if id.is_nil() {
            bail!("new registration nil UUID");
        }
        self.binding.infobase = id;
        Ok(id)
    }

    fn load(&mut self, infobase: Uuid) -> Result<()> {
        if infobase != self.binding.infobase {
            bail!("managed load target drift");
        }
        // The intent is retained even if the native response is lost.
        self.admitted_load.insert(infobase);
        let user = self.options.infobase_user.clone();
        let password = self.options.infobase_password.clone();
        self.authenticated_registration(Some(&user), Some(&password))?;
        #[cfg(windows)]
        if self
            .protected
            .as_ref()
            .is_some_and(|protected| protected.thin_client.is_some())
        {
            let current = self
                .observe()
                .context("managed load post-authentication census")?;
            require_sole_target_inventory(&current, &self.binding, &self.admitted_load)
                .context("managed load post-authentication target inventory")?;
            let protected = self
                .protected
                .as_mut()
                .context("managed load thin-client authority")?;
            let client = protected
                .thin_client
                .as_ref()
                .context("managed load thin-client authority")?;
            client.check().context("managed load thin-client image")?;
            let client_ports = [self.options.cluster_port]
                .into_iter()
                .chain(self.options.worker_first..=self.options.worker_last);
            protected
                .network
                .admit_thin_client(client_ports, &client.path)
                .context("managed load thin-client admission")?;
        }
        Ok(())
    }

    fn observe_thin_client_before_commit(&mut self, worker: &WorkingProcess) -> Result<()> {
        self.recheck_thin_client(worker)
    }

    fn observe_thin_client_after_handoff(
        &mut self,
        worker: &WorkingProcess,
        journal: &mut Journal,
    ) -> Result<()> {
        self.observe_thin_client(worker, true, journal)
    }

    fn turn_off(&mut self, postcommit: &Observation) -> Result<()> {
        require_sole_target_inventory(postcommit, &self.binding, &self.admitted_load)?;
        let (worker_id, identity) = postcommit
            .worker
            .as_ref()
            .context("working process missing after commit")?;
        self.operation_phase(self.options.timeout, |runtime| {
            let deadline = runtime
                .operation_phase_deadline
                .context("managed retire deadline missing")?;
            retire_after_preflight(
                runtime,
                deadline,
                Instant::now,
                |runtime| {
                    // The orchestrator just verified the complete post-commit observation.
                    // Give the one dispatch fresh endpoint and retained worker checks.
                    runtime.require_private_endpoint()?;
                    let handle = runtime
                        .workers
                        .get(worker_id)
                        .context("original managed worker handle absent")?;
                    if handle.identity != *identity || handle.has_exited()? {
                        bail!("managed handoff identity drift");
                    }
                    Ok(())
                },
                |runtime| {
                    runtime.rac_on_checked_endpoint(
                        vec![
                            "process".into(),
                            "turn-off".into(),
                            format!("--cluster={}", runtime.binding.cluster),
                            format!("--process={worker_id}"),
                        ],
                        false,
                        true,
                    )?;
                    Ok(())
                },
            )
        })
    }

    fn wait_for_replacement(
        &mut self,
        original: &WorkingProcess,
        journal: &Journal,
    ) -> Result<Observation> {
        self.operation_phase(self.handoff_observation_budget(), |runtime| {
            let deadline = runtime
                .operation_phase_deadline
                .context("managed replacement deadline missing")?;
            let observation = await_replacement(deadline, original, || {
                journal.require_original()?;
                let observed = runtime.observe_workers(Some(original))?;
                require_sole_target_inventory(
                    &observed.observation,
                    &runtime.binding,
                    &runtime.admitted_load,
                )?;
                let original_exited = runtime
                    .workers
                    .get(&original.0)
                    .context("original managed worker handle absent")?
                    .has_exited()?;
                journal.require_original()?;
                Ok((observed, original_exited))
            })?;
            let (id, identity) = observation.worker.as_ref().context("replacement absent")?;
            let handle = runtime
                .workers
                .get(id)
                .context("replacement handle absent")?;
            if handle.identity != *identity || handle.has_exited()? {
                bail!("managed replacement exited or changed before handoff confirmation");
            }
            Ok(observation)
        })
    }

    fn stop_owned(&mut self, journal: &mut Journal) -> Result<()> {
        if self.failed
            || self.cold
            || !self.authenticated_boundary
            || self.startup_deadline.is_some()
            || self.collectors.iter().any(|child| !child.terminal_proved())
        {
            bail!("unproved original administration/collector forbids owned shutdown");
        }
        let stop_wait = self.options.timeout.min(Duration::from_secs(5));
        // Attestation uses multiple authenticated reads. Each original child
        // has its own command deadline; exhausting one still retains it.
        // No process is signaled until the entire original graph is proved.
        let observation = self.observe().context("owned shutdown attestation")?;
        require_sole_target_inventory(&observation, &self.binding, &self.admitted_load)
            .context("owned shutdown target inventory")?;
        self.require_private_endpoint()
            .context("owned shutdown endpoint attestation")?;
        #[cfg(windows)]
        if let Some(protected) = &self.protected {
            protected.job.seal_for_shutdown()?;
            journal.append("cold_job_sealed", ())?;
        }
        let mut rows = self.operation_phase(self.handoff_observation_budget(), |runtime| {
            loop {
                runtime.shutdown_handles.clear();
                match runtime.prepare_shutdown_graph() {
                    Err(error) if error.is::<ShutdownMembershipChanged>() && !runtime.failed => {
                        // Retry only before the first stop. No incomplete graph
                        // supplies authority for a signal.
                        runtime.startup_remaining()?;
                    }
                    result => return result,
                }
            }
        })?;
        self.console_tool.check()?;
        journal.append(
            "cold_console_lifecycle_tool",
            (&self.console_tool.path, &self.console_tool.digest),
        )?;
        journal.append(
            "cold_descendants_retained",
            self.shutdown_handles
                .values()
                .map(|handle| &handle.identity)
                .collect::<Vec<_>>(),
        )?;

        // Stop the spawning anchor first, after retaining the complete union.
        // Every signal uses an original handle, never a fresh PID lookup.
        for (agent, expected) in [
            (true, self.binding.agent.clone()),
            (false, self.binding.ras.clone()),
        ] {
            if !agent {
                rows = self
                    .shutdown_census()
                    .context("owned shutdown before-signal census")?;
                self.require_shutdown_members(&rows)
                    .context("owned shutdown membership")?;
            }
            self.console_tool.check()?;
            let row = rows
                .iter()
                .find(|row| row.pid == expected.pid)
                .context("original shutdown anchor census absent")?;
            journal.append("cold_direct_stop_intent", &expected)?;
            let anchor = if agent {
                &mut self.agent
            } else {
                &mut self.ras
            };
            anchor
                .as_mut()
                .context("original shutdown anchor handle absent")?
                .stop_exact(row, &expected, stop_wait)
                .context("owned shutdown anchor stop")?;
            journal.append("cold_direct_stop_confirmed", &expected)?;
        }
        // The agent cannot spawn replacements now. Descendants that exited
        // naturally are proved through their retained kernel handles.
        let pids: Vec<_> = self.shutdown_handles.keys().copied().collect();
        for pid in pids {
            let rows = self
                .shutdown_census()
                .context("owned shutdown before-signal census")?;
            self.require_shutdown_members(&rows)?;
            self.console_tool.check()?;
            let handle = self
                .shutdown_handles
                .get(&pid)
                .context("retained shutdown handle absent")?;
            if let Some(row) = rows.iter().find(|row| row.pid == pid) {
                if handle.has_exited()? {
                    journal.append("cold_natural_exit_confirmed", &handle.identity)?;
                    continue;
                }
                journal.append("cold_direct_stop_intent", &handle.identity)?;
                handle
                    .stop_exact(row, stop_wait)
                    .context("owned shutdown descendant stop")?;
                journal.append("cold_direct_stop_confirmed", &handle.identity)?;
            } else {
                handle.require_exited()?;
                journal.append("cold_natural_exit_confirmed", &handle.identity)?;
            }
        }
        // No descendant can still hold an inherited anchor pipe now. Only at
        // this point prove EOF; a failure remains unproved, never cold/undo.
        for anchor in [&mut self.agent, &mut self.ras] {
            anchor
                .as_mut()
                .context("original shutdown anchor absent")?
                .completed(stop_wait)
                .context("owned shutdown pipe proof")?;
        }
        self.cold = true;
        self.require_cold()
            .context("owned shutdown terminal proof")?;
        #[cfg(windows)]
        if let Some(protected) = &mut self.protected {
            let deadline = super::command::deadline(None, self.options.timeout)?;
            protected
                .network
                .close()
                .context("owned shutdown network close")?;
            super::child::require_deadline(deadline).context("owned shutdown network close")?;
            journal.append("protected_network_closed", ())?;
        }
        Ok(())
    }

    fn require_cold(&mut self) -> Result<()> {
        self.console_tool.check()?;
        if !self.cold
            || self.failed
            || !self.authenticated_boundary
            || self.collectors.iter().any(|child| !child.terminal_proved())
            || !self
                .agent
                .as_ref()
                .is_some_and(OriginalChild::terminal_proved)
            || !self
                .ras
                .as_ref()
                .is_some_and(OriginalChild::terminal_proved)
        {
            bail!("owned original exit/pipe/admin proof incomplete");
        }
        for handle in self.shutdown_handles.values() {
            handle.require_exited()?;
        }
        let rows = self.shutdown_census()?;
        self.require_shutdown_members(&rows)?;
        if rows.iter().any(|row| self.is_shutdown_member(row)) {
            bail!("owned shutdown process still present or replaced; no undo");
        }
        let ports = self.selected_ports();
        let raw = self.shell(format!("$ErrorActionPreference='Stop'; if(@(Get-NetTCPConnection -State Listen -ErrorAction Stop | Where-Object {{ $_.LocalPort -in @({ports}) }}).Count) {{throw 'cold private listener present'}}; 'EMPTY'"))?;
        if raw.trim() != "EMPTY" {
            bail!("cold private listener absence unproved");
        }
        #[cfg(windows)]
        if let Some(protected) = &self.protected {
            protected.job.require_empty()?;
        }
        Ok(())
    }
}

impl NativeRuntime {
    fn private_ports(&self) -> Vec<u16> {
        [
            self.options.agent_port,
            self.options.cluster_port,
            self.options.ras_port,
        ]
        .into_iter()
        .chain(self.options.worker_first..=self.options.worker_last)
        .collect()
    }

    fn selected_ports(&self) -> String {
        self.private_ports()
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }

    fn shutdown_census(&mut self) -> Result<Vec<CensusIdentity>> {
        self.operation_phase(self.options.timeout, |runtime| {
            #[cfg(windows)]
            let ports = runtime.protected.as_ref().map(|_| runtime.private_ports());
            #[cfg(not(windows))]
            let ports: Option<Vec<u16>> = None;
            loop {
                match runtime.collect_census(ports.as_deref(), CensusPurpose::ColdShutdown) {
                    Ok(census) => return Ok(census.owned),
                    Err(error) if !runtime.failed && error.is::<ShutdownMembershipChanged>() => {
                        // A fresh complete census must prove every listener and
                        // process. An incomplete sample supplies no authority.
                        runtime.startup_remaining()?;
                    }
                    Err(error) => return Err(error),
                }
            }
        })
    }

    fn prepare_shutdown_graph(&mut self) -> Result<Vec<CensusIdentity>> {
        let first = self
            .shutdown_census()
            .context("owned shutdown graph census")?;
        let second = self
            .shutdown_census()
            .context("owned shutdown graph census")?;
        let previous = self.descendants(&first)?;
        let current = self.descendants(&second)?;
        #[cfg(windows)]
        let protected = self.protected.is_some();
        #[cfg(not(windows))]
        let protected = false;
        let stable = |row: &&CensusIdentity| {
            !protected || !is_shutdown_helper(row, &self.binding, &self.options.platform_bin)
        };
        let stable_previous = previous.into_iter().filter(stable).collect::<Vec<_>>();
        let stable_current = current.iter().copied().filter(stable).collect::<Vec<_>>();
        require_shutdown_graph(
            &stable_previous,
            &stable_current,
            &self.options.platform_bin,
            &self.console_tool.path,
            &self.binding,
        )
        .context("owned shutdown graph identity")?;
        if protected {
            // Validate every member of the current graph, including helpers
            // that were launched between the two censuses.
            require_shutdown_graph(
                &current,
                &current,
                &self.options.platform_bin,
                &self.console_tool.path,
                &self.binding,
            )
            .context("owned shutdown graph identity")?;
        }
        let root = self.binding.root.to_string_lossy().to_ascii_lowercase();
        for rows in [&first, &second] {
            if rows.iter().any(|row| {
                row.command.to_ascii_lowercase().contains(&root)
                    && !current.iter().any(|owned| owned.pid == row.pid)
                    && !(protected
                        && is_shutdown_helper(row, &self.binding, &self.options.platform_bin))
            }) {
                bail!("foreign process names shutdown root; no signal");
            }
        }
        for row in current {
            if row.pid != self.binding.agent.pid && row.pid != self.binding.ras.pid {
                let handle = match KernelProcess::bind_for_shutdown(row) {
                    Ok(handle) => handle,
                    Err(error) => {
                        let current = self.shutdown_census()?;
                        if !current.iter().any(|process| process.pid == row.pid) {
                            // Never signal from the older sample. Rebuild the graph
                            // if the failed binding is gone in a complete census.
                            return Err(ShutdownMembershipChanged.into());
                        }
                        let code = error
                            .downcast_ref::<std::io::Error>()
                            .and_then(std::io::Error::raw_os_error);
                        return Err(error).context(ShutdownHandleBinding { pid: row.pid, code });
                    }
                };
                #[cfg(windows)]
                if let Some(protected) = &self.protected
                    && is_shutdown_helper(row, &self.binding, &self.options.platform_bin)
                {
                    handle.require_job(&protected.job)?;
                }
                self.shutdown_handles.insert(row.pid, handle);
            }
        }
        #[cfg(windows)]
        if let Some(protected) = &self.protected {
            // The original Job is checked directly after the current graph's
            // handles are bound, before stopping the spawning anchor.
            let active = protected.job.process_ids()?;
            if !active.contains(&self.binding.agent.pid)
                || !active.contains(&self.binding.ras.pid)
                || active.iter().any(|pid| {
                    *pid != self.binding.agent.pid
                        && *pid != self.binding.ras.pid
                        && !self.shutdown_handles.contains_key(pid)
                })
            {
                return Err(ShutdownMembershipChanged.into());
            }
            return Ok(second);
        }
        let rows = self
            .shutdown_census()
            .context("owned shutdown before-signal census")?;
        self.require_shutdown_members(&rows)
            .context("owned shutdown membership")?;
        Ok(rows)
    }

    fn collect_census(
        &mut self,
        native_ports: Option<&[u16]>,
        purpose: CensusPurpose,
    ) -> Result<ShutdownCensus> {
        let root = self.binding.root.to_string_lossy().replace('\'', "''");
        let seeds: BTreeSet<_> = self
            .agent
            .as_ref()
            .map(OriginalChild::pid)
            .into_iter()
            .chain(self.ras.as_ref().map(OriginalChild::pid))
            .chain(self.shutdown_handles.keys().copied())
            .collect();
        let text = seeds
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let script = shutdown_census_script(
            &root,
            &text,
            &self.selected_ports(),
            native_ports.is_some(),
            purpose.is_bracketed(),
        );
        let original_index = self.collectors.len();
        if self.census_observers.len() >= 1024 {
            self.failed = true;
            bail!("bounded original census custody required");
        }
        let slot = self.census_observers.len();
        self.census_observers.push(CensusObserverRecord {
            original_index,
            row: None,
            bound: None,
        });
        let result = (|| {
            let raw = self.shell_with_policy(script, census_collector_text)?;
            if self.collectors.len() != original_index + 1
                || self.census_observers[slot].original_index != original_index
            {
                bail!("same dispatched census collector slot required");
            }
            let mut census: ShutdownCensus = serde_json::from_str(&raw)
                .context("bounded observer/owned/opaque-foreign census shape")?;
            self.census_observers[slot].row = Some(census.observer.identity.clone());
            let original = self
                .collectors
                .get_mut(original_index)
                .context("original census collector absent")?;
            let bound =
                original.bind_completed_census(&census.observer.identity, raw.as_bytes())?;
            self.census_observers[slot].bound = Some(bound);
            require_census_observer(
                &census,
                &seeds,
                self.census_observers[slot]
                    .bound
                    .as_ref()
                    .context("original observer binding absent")?,
            )?;
            if let Some(ports) = native_ports {
                if !census.listeners.is_empty() {
                    bail!("unexpected shell listeners alongside native TCP census");
                }
                if !purpose.is_bracketed() {
                    census.listeners = self.endpoint_listeners(ports)?;
                }
            }
            self.collectors
                .get_mut(original_index)
                .context("original census collector lost")?
                .require_command_current()?;
            #[cfg(windows)]
            if purpose.is_bracketed() {
                let job = &self.protected.as_ref().context("startup Job missing")?.job;
                let image = self.options.platform_bin.join("dbda.exe");
                for row in census
                    .owned
                    .iter_mut()
                    .filter(|row| row.executable.as_os_str().is_empty())
                {
                    row.executable = listeners::recover_startup_helper_image(
                        row.pid,
                        row.birth_filetime,
                        job,
                        &image,
                    )
                    .with_context(|| CensusCollectorFailure::Incomplete {
                        role: "selected process",
                        pid: row.pid,
                        fields: 1,
                        birth: Some(row.birth_filetime),
                        provenance: Some(IncompleteCimProvenance {
                            parent: row.parent,
                            image: CimImage::Dbda,
                            selection: 6,
                            kernel: None,
                        }),
                    })?;
                }
            }
            require_shutdown_census(&census, &seeds)?;
            Ok(census)
        })();
        if let Err(error) = &result {
            if purpose == CensusPurpose::ColdShutdown
                && !self.failed
                && self.collectors.len() == original_index + 1
                && self.census_observers[slot].original_index == original_index
            {
                let refusal = error.downcast_ref::<CensusCollectorFailure>();
                #[cfg(windows)]
                let protected = self.protected.is_some();
                #[cfg(not(windows))]
                let protected = false;
                let retryable_helper = refusal.is_some_and(|failure| {
                    is_incomplete_shutdown_helper(failure)
                        || is_retained_shutdown_helper_refusal(
                            failure,
                            &self.shutdown_handles,
                            self.binding.agent.pid,
                            &self.options.platform_bin,
                            protected,
                        )
                });
                #[cfg(windows)]
                let retryable_helper = retryable_helper
                    || self.protected.as_ref().is_some_and(|protected| {
                        refusal
                            .and_then(root_marked_shutdown_helper)
                            .is_some_and(|(pid, birth)| {
                                matches!(
                                    listeners::job_pid_diagnostic(pid, birth, &protected.job),
                                    listeners::JobPidState::LiveOriginal
                                        | listeners::JobPidState::ExitedOriginal
                                )
                            })
                    });
                if (missing_shutdown_listener_pid(error).is_some()
                    && self.census_observers[slot].bound.is_some()
                    && self.collectors[original_index].terminal_proved())
                    || (retryable_helper
                        && completed_census_refusal(
                            &mut self.collectors[original_index],
                            |receipt| Some(receipt) == refusal,
                        ))
                {
                    return result.context(ShutdownMembershipChanged);
                }
            }
            if (purpose.is_bracketed() && incomplete_selected_birth(error).is_some())
                || (purpose == CensusPurpose::StartupBracket && is_cim_snapshot_failure(error))
            {
                return result;
            }
            if purpose != CensusPurpose::Standalone
                && !self.failed
                && is_measured_postauth_cim_failure(error)
                && self.collectors.len() == original_index + 1
                && self.census_observers[slot].original_index == original_index
                && completed_census_refusal(
                    &mut self.collectors[original_index],
                    is_measured_postauth_cim_refusal,
                )
            {
                // The exact original helper returned its typed, terminal
                // refusal. No process rows from it can authorize anything.
                return result;
            }
            self.failed = true;
        }
        result
    }

    fn read_census_attestation<T>(
        &mut self,
        mut read: impl FnMut(&mut Self, CensusPurpose) -> Result<T>,
    ) -> Result<T> {
        #[cfg(windows)]
        let protected = self.protected.is_some() && self.authenticated_boundary && !self.failed;
        #[cfg(not(windows))]
        let protected = false;
        if !protected {
            return read(self, CensusPurpose::Standalone);
        }

        // Two census reads were already allowed a command deadline each.
        // The rejected attempt and its replacement must share that budget
        // and any tighter deadline owned by the parent operation.
        let previous = self.startup_deadline;
        let previous_operation = self.operation_phase_deadline;
        let outer = previous.into_iter().chain(previous_operation).min();
        let deadline = super::command::deadline(outer, self.options.timeout.saturating_mul(2))?;
        self.startup_deadline = Some(deadline);
        self.operation_phase_deadline = previous_operation.map(|_| deadline);
        let result = retry_postauth_cim_attestation(deadline, || {
            let result = read(self, CensusPurpose::AuthenticatedRead);
            (result, self.failed)
        });
        self.startup_deadline = previous;
        self.operation_phase_deadline = previous_operation;
        if result.is_err() {
            self.failed = true;
        }
        result
    }

    fn is_shutdown_member(&self, row: &CensusIdentity) -> bool {
        row.pid == self.binding.agent.pid
            || row.pid == self.binding.ras.pid
            || self.shutdown_handles.contains_key(&row.pid)
            || row
                .command
                .to_ascii_lowercase()
                .contains(&self.binding.root.to_string_lossy().to_ascii_lowercase())
            || row.parent == self.binding.agent.pid
            || row.parent == self.binding.ras.pid
            || self.shutdown_handles.contains_key(&row.parent)
    }

    fn require_shutdown_members(&self, rows: &[CensusIdentity]) -> Result<()> {
        for (child, expected) in [
            (&self.agent, &self.binding.agent),
            (&self.ras, &self.binding.ras),
        ] {
            match rows.iter().find(|row| row.pid == expected.pid) {
                Some(row) => require_shutdown_identity(row, expected)?,
                None if child
                    .as_ref()
                    .is_some_and(OriginalChild::direct_exit_proved) => {}
                None => bail!("original shutdown anchor absent without original direct exit proof"),
            }
        }
        for handle in self.shutdown_handles.values() {
            match rows.iter().find(|row| row.pid == handle.identity.pid) {
                Some(row) => handle.require_census_identity(row)?,
                None => handle.require_exited()?,
            }
        }
        for row in rows.iter().filter(|row| self.is_shutdown_member(row)) {
            if row.pid != self.binding.agent.pid
                && row.pid != self.binding.ras.pid
                && !self.shutdown_handles.contains_key(&row.pid)
            {
                return Err(ShutdownMembershipChanged.into());
            }
        }
        Ok(())
    }

    pub(super) fn require_endpoint(&self, rac: &Path, endpoint: &str, server: &str) -> Result<()> {
        if rac != self.rac.path
            || endpoint != format!("localhost:{}", self.options.ras_port)
            || server != self.options.database_server
        {
            bail!("managed runtime endpoint does not match original creator");
        }
        Ok(())
    }

    #[allow(dead_code)] // No command runs the guarded undo yet.
    pub(super) fn require_cold_sql_target(&self, sql: &crate::sql::SqlExec) -> Result<()> {
        if sql.server() != self.options.database_server || sql.client().is_none() {
            bail!("cold undo SQL endpoint/backend differs from original creator");
        }
        Ok(())
    }

    pub(super) fn verify_target_profile(
        &mut self,
        claimed: crate::mssql_platform_profile::MssqlNativePlatformProfile,
        options: crate::mssql_platform_profile::MssqlNativeProfileVerificationOptions<'_>,
    ) -> Result<crate::mssql_platform_profile::MssqlNativeProfileVerification> {
        self.require_endpoint(options.rac, options.ras_endpoint, options.server)?;
        if options.database != self.binding.database
            || options.cluster_id != Some(self.binding.cluster)
            || options.infobase_id != Some(self.binding.infobase)
        {
            bail!("managed profile target identity drift");
        }
        let agent_version = self.rac(vec!["agent".into(), "version".into()], true, true)?;
        let registration =
            self.authenticated_registration(options.infobase_user, options.infobase_pwd)?;
        let evidence = match &registration {
            RegistrationRead::Rac(raw) => ManagedRegistrationEvidence::Rac(raw),
            #[cfg(windows)]
            RegistrationRead::WorkingProcess(receipt) => {
                ManagedRegistrationEvidence::WorkingProcess(receipt)
            }
        };
        crate::mssql_platform_profile::verify_mssql_native_profile_managed_observation(
            claimed,
            options,
            &self.credentials(),
            &agent_version,
            evidence,
        )
    }

    fn authenticated_registration(
        &mut self,
        user: Option<&str>,
        password: Option<&str>,
    ) -> Result<RegistrationRead> {
        if user.is_none() && password.is_some() {
            bail!("infobase password requires user");
        }
        #[cfg(windows)]
        if self.protected.is_some() {
            return self
                .read_protected_registration(user, password)
                .map(RegistrationRead::WorkingProcess);
        }

        let mut args = vec![
            "infobase".into(),
            "info".into(),
            format!("--cluster={}", self.binding.cluster),
            format!("--infobase={}", self.binding.infobase),
        ];
        if let Some(user) = user {
            args.extend([
                format!("--infobase-user={user}"),
                format!("--infobase-pwd={}", password.unwrap_or_default()),
            ]);
        }
        self.rac(args, false, true).map(RegistrationRead::Rac)
    }

    #[cfg(windows)]
    fn register_protected(&mut self) -> Result<Uuid> {
        let observation_budget = self.options.timeout.saturating_mul(2);
        let worker = self
            .operation_phase(observation_budget, |runtime| {
                runtime
                    .protected
                    .as_ref()
                    .context("protected owner absent")?
                    .network
                    .verify()?;
                let before = runtime.observe_infobase_worker()?;
                runtime.require_registration_observation(&before.observation, &BTreeSet::new())?;
                runtime.infobase_worker_endpoint(&before)
            })
            .context("managed registration preflight")?;

        let operation = infobase_com::Operation::Register(infobase_com::Registration {
            server: self.options.database_server.clone(),
            database: self.binding.database.clone(),
            sql_user: self.options.database_user.clone(),
            sql_password: self.options.database_password.clone(),
        });
        let result = self
            .operation_phase(self.options.timeout, |runtime| {
                runtime.call_protected_worker(worker.2, None, None, operation)
            })
            .context("original managed registration COM command")?;
        if !matches!(result, infobase_com::Outcome::Registered) {
            bail!("original COM registration response shape");
        }

        // COM does not return the RAC UUID. Use the sole authenticated
        // summary from the independent post-command observation.
        let id = self
            .operation_phase(observation_budget, |runtime| {
                let after = runtime.observe_infobase_worker()?;
                let id = runtime.sole_new_registration_id(&after.registration_rows)?;
                runtime
                    .require_registration_observation(&after.observation, &BTreeSet::from([id]))?;
                if runtime.infobase_worker_endpoint(&after)? != worker {
                    bail!("owned infobase worker changed during registration");
                }
                Ok(id)
            })
            .context("managed registration confirmation after the original COM response")?;
        self.binding.infobase = id;
        Ok(id)
    }

    #[cfg(windows)]
    fn sole_new_registration_id(&self, rows: &[BTreeMap<String, String>]) -> Result<Uuid> {
        let [row] = rows else {
            bail!("sole managed registration receipt absent");
        };
        let name = row
            .get("name")
            .context("registered infobase name missing")?;
        let unquoted = name
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'));
        if name != &self.binding.database && unquoted != Some(self.binding.database.as_str()) {
            bail!("managed registration name changed");
        }
        let id = Uuid::parse_str(
            row.get("infobase")
                .context("registered infobase UUID missing")?,
        )?;
        if id.is_nil() {
            bail!("registered infobase UUID nil");
        }
        Ok(id)
    }

    fn handoff_observation_budget(&self) -> Duration {
        self.options
            .timeout
            .saturating_mul(8)
            .min(Duration::from_secs(900))
    }

    fn operation_phase<T>(
        &mut self,
        limit: Duration,
        operation: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let previous = self.operation_phase_deadline;
        let outer = [self.startup_deadline, previous]
            .into_iter()
            .flatten()
            .min();
        let deadline = phase_deadline(outer, Instant::now(), limit)?;
        self.operation_phase_deadline = Some(deadline);
        let result = operation(self);
        self.operation_phase_deadline = previous;
        if result.is_ok() && Instant::now() >= deadline {
            self.failed = true;
            bail!("managed operation phase deadline expired; no late confirmation");
        }
        result
    }

    #[cfg(windows)]
    fn require_registration_observation(
        &self,
        observation: &Observation,
        registrations: &BTreeSet<Uuid>,
    ) -> Result<()> {
        if self.failed
            || !self.binding.infobase.is_nil()
            || !self.admitted_load.is_empty()
            || observation.binding != self.binding
            || &observation.registrations != registrations
            || !observation.loaded.is_empty()
            || !observation.password_only_admins_exact
            || !observation.authenticated_inventory_exact
            || !observation.lease_original_handle_exact
            || observation.unknown_administration
            || !self.exact_startup_worker(observation.worker.as_ref())
        {
            bail!("protected startup authority changed around registration");
        }
        Ok(())
    }

    #[cfg(windows)]
    fn read_protected_registration(
        &mut self,
        user: Option<&str>,
        password: Option<&str>,
    ) -> Result<ManagedPhysicalRegistration> {
        let observation_budget = self.options.timeout.saturating_mul(2);
        let worker = self
            .operation_phase(observation_budget, Self::loaded_infobase_endpoint)
            .context("managed infobase read preflight")?;
        let result = self
            .operation_phase(self.options.timeout, |runtime| {
                runtime.call_protected_worker(
                    worker.2,
                    user,
                    password,
                    infobase_com::Operation::Read,
                )
            })
            .context("original managed infobase read COM command");
        if self.failed {
            return result.and_then(|_| anyhow::bail!("unproved original infobase operation"));
        }
        let after = self
            .operation_phase(observation_budget, Self::loaded_infobase_endpoint)
            .context("managed infobase read confirmation")?;
        if after != worker {
            self.failed = true;
            bail!("owned infobase worker changed during administrative read");
        }
        let infobase_com::Outcome::Read(receipt) = result? else {
            bail!("original COM read response shape");
        };
        receipt
            .require_target(&self.options.database_server, &self.binding.database)
            .context("managed infobase authenticated physical readback")?;
        Ok(receipt)
    }

    #[cfg(windows)]
    fn call_protected_worker(
        &mut self,
        port: u16,
        user: Option<&str>,
        password: Option<&str>,
        operation: infobase_com::Operation,
    ) -> Result<infobase_com::Outcome> {
        if self.failed
            || self
                .protected
                .as_ref()
                .is_some_and(|protected| protected.pending_com.is_some())
        {
            bail!("unproved original infobase operation");
        }
        let deadline = self
            .operation_phase_deadline
            .context("shared infobase command phase deadline missing")?;
        super::child::require_deadline(deadline)?;
        let protected = self.protected.as_mut().context("protected owner absent")?;
        protected.connector.check()?;
        protected.caller.check()?;
        let request = infobase_com::Request {
            dll: protected.connector.path.clone(),
            port,
            cluster_user: self.administrator.clone(),
            cluster_password: self.password.clone(),
            infobase_user: user.unwrap_or_default().into(),
            infobase_password: password.unwrap_or_default().into(),
        };
        let permit = match protected
            .network
            .admit_image([port], &protected.caller.path)
        {
            Ok(permit) => permit,
            Err(error) => {
                self.failed = true;
                return Err(error);
            }
        };
        let started = super::child::require_deadline(deadline)
            .and_then(|_| infobase_com::Call::spawn(request, operation, deadline));
        match started {
            Ok(call) => protected.pending_com = Some(call),
            Err(error) => {
                if let Err(revoke) = protected.network.revoke_image(&permit) {
                    self.failed = true;
                    return Err(revoke);
                }
                return Err(error);
            }
        }
        let call = protected
            .pending_com
            .as_mut()
            .context("original COM call missing")?;
        let result = match call.complete(deadline) {
            Ok(result) => result,
            Err(error) => {
                self.failed = true;
                return Err(error);
            }
        };
        protected.pending_com = None;
        if let Err(error) = protected.network.revoke_image(&permit) {
            self.failed = true;
            return Err(error);
        }
        result
    }

    #[cfg(windows)]
    fn observe_infobase_worker(&mut self) -> Result<WorkerObservation> {
        let mut observed = self.observe_workers(None)?;
        observed.observation.worker = observed.workers.pop();
        Ok(observed)
    }

    #[cfg(windows)]
    fn loaded_infobase_endpoint(&mut self) -> Result<(Uuid, ProcessIdentity, u16)> {
        let observed = self.observe_infobase_worker()?;
        require_sole_target_inventory(&observed.observation, &self.binding, &self.admitted_load)?;
        self.infobase_worker_endpoint(&observed)
    }

    #[cfg(windows)]
    fn infobase_worker_endpoint(
        &mut self,
        observed: &WorkerObservation,
    ) -> Result<(Uuid, ProcessIdentity, u16)> {
        let (worker, identity) = observed
            .observation
            .worker
            .as_ref()
            .context("owned infobase worker missing")?;
        let port = observed
            .sole_worker_port
            .context("owned infobase worker port absent or ambiguous")?;
        if !(self.options.worker_first..=self.options.worker_last).contains(&port) {
            bail!("infobase worker endpoint identity changed");
        }
        self.require_private_endpoint()?;
        let listeners = listeners::selected(&[port])?;
        if listeners.is_empty()
            || listeners
                .iter()
                .any(|listener| listener.pid != identity.pid)
        {
            bail!("infobase worker listener ownership unproved");
        }
        Ok((*worker, identity.clone(), port))
    }

    fn credentials(&self) -> ManagedRacReadAuth<'_> {
        ManagedRacReadAuth {
            agent_user: &self.administrator,
            agent_password: &self.password,
            cluster_user: &self.administrator,
            cluster_password: &self.password,
        }
    }

    fn execute<T>(
        &mut self,
        tool: &Tool,
        argv: &[String],
        policy: impl FnOnce((i32, Vec<u8>, Vec<u8>)) -> Result<T>,
    ) -> Result<T> {
        let deadline = match self.operation_phase_deadline {
            Some(phase) => phase_deadline(Some(phase), Instant::now(), self.options.timeout)?,
            None => super::command::deadline(self.startup_deadline, self.options.timeout)?,
        };
        #[cfg(windows)]
        let protected_root = self.protected.as_ref().map(|_| self.binding.root.as_path());
        #[cfg(not(windows))]
        let protected_root = None;
        super::command::run(
            &mut self.failed,
            &mut self.collectors,
            deadline,
            || tool.check(),
            || OriginalChild::spawn_at(&tool.path, argv, deadline, protected_root),
            policy,
        )
    }

    fn startup_remaining(&self) -> Result<Duration> {
        let deadline = self
            .startup_deadline
            .into_iter()
            .chain(self.operation_phase_deadline)
            .min();
        remaining_budget(deadline, Instant::now(), self.options.timeout)
    }

    fn shell(&mut self, script: String) -> Result<String> {
        self.shell_with_policy(script, super::command::strict_text)
    }

    fn shell_with_policy<T>(
        &mut self,
        script: String,
        policy: impl FnOnce((i32, Vec<u8>, Vec<u8>)) -> Result<T>,
    ) -> Result<T> {
        let tool = self.pwsh.clone();
        let argv = vec![
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-Command".into(),
            script,
        ];
        self.execute(&tool, &argv, policy)
    }

    fn census(&mut self) -> Result<Vec<CensusIdentity>> {
        // Full identities are required only for the original graph, root
        // markers and selected listeners. Opaque foreign service facts grant
        // no registration, worker or signal authority.
        Ok(self.collect_census(None, CensusPurpose::Standalone)?.owned)
    }
    fn endpoint_listeners(&mut self, ports: &[u16]) -> Result<Vec<Listener>> {
        #[cfg(windows)]
        if self.protected.is_some() {
            return listeners::selected(ports);
        }
        let selected = ports
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let raw = self.shell(format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $p=@(Get-NetTCPConnection -State Listen -ErrorAction Stop | Where-Object {{ $_.LocalPort -in @({selected}) }} | Select-Object -First 513); if($p.Count -gt 512){{throw 'listener bound'}}; $r=@($p | ForEach-Object {{ @{{port=[uint16]$_.LocalPort;pid=[uint32]$_.OwningProcess}} }}); ConvertTo-Json -InputObject $r -Compress"))?;
        let listeners: Vec<Listener> =
            serde_json::from_str(&raw).context("managed listener shape")?;
        Ok(listeners)
    }

    /// No command is addressed to a port merely because it was vacant at
    /// creation. Bind every current listener between two complete censuses.
    fn require_private_endpoint(&mut self) -> Result<()> {
        for tool in &self.anchor_tools {
            tool.check()?;
        }
        let ports = self.private_ports();
        #[cfg(windows)]
        if self.protected.is_some() {
            return match self.protected_endpoint_censuses(&ports) {
                Ok(Some(_)) => Ok(()),
                Ok(None) => bail!("managed private endpoint is not ready"),
                Err(error) => {
                    self.failed = true;
                    Err(error)
                }
            };
        }
        let (first, listeners, second) = self.read_census_attestation(|runtime, purpose| {
            let first = runtime.collect_census(None, purpose)?;
            let listeners = runtime.endpoint_listeners(&ports)?;
            let second = runtime.collect_census(None, purpose)?;
            Ok((first, listeners, second))
        })?;
        if !self.require_endpoint_pair(&first.owned, &listeners, &second.owned)? {
            bail!("managed private endpoint is not ready");
        }
        Ok(())
    }

    fn worker_observation_censuses(&mut self) -> Result<OwnedCensusPair> {
        #[cfg(windows)]
        if self.protected.is_some() {
            let ports = self.private_ports();
            return self
                .protected_endpoint_censuses(&ports)?
                .context("managed private endpoint is not ready during worker observation");
        }
        self.read_census_attestation(|runtime, purpose| {
            let first = runtime.collect_census(None, purpose)?.owned;
            let second = runtime.collect_census(None, purpose)?.owned;
            Ok((first, second))
        })
    }

    fn transition_observation_census(&mut self) -> Result<Vec<CensusIdentity>> {
        #[cfg(windows)]
        if self.protected.is_some() {
            let ports = self.private_ports();
            return self
                .protected_endpoint_censuses(&ports)?
                .map(|(_, second)| second)
                .context("managed private endpoint is not ready during worker transition");
        }
        self.census()
    }

    fn require_endpoint_pair(
        &mut self,
        first: &[CensusIdentity],
        listeners: &[Listener],
        second: &[CensusIdentity],
    ) -> Result<bool> {
        let result = (|| -> Result<bool> {
            for (anchor, expected) in [
                (&mut self.agent, &self.binding.agent),
                (&mut self.ras, &self.binding.ras),
            ] {
                let anchor = anchor
                    .as_mut()
                    .context("managed original endpoint handle absent")?;
                if !anchor.alive()? {
                    bail!("original endpoint anchor exited");
                }
                for rows in [first, second] {
                    let row = rows
                        .iter()
                        .find(|r| r.pid == anchor.pid())
                        .context("endpoint census anchor absent")?;
                    if anchor.bind_census(row)? != *expected {
                        bail!("endpoint anchor drift");
                    }
                }
            }
            let a = self.descendants(first)?;
            let b = self.descendants(second)?;
            let listeners_owned = listener_authority(
                listeners,
                &a,
                &b,
                &self.options.platform_bin,
                &self.binding.root,
                first,
                second,
                (self.options.agent_port, self.binding.agent.pid),
                (self.options.ras_port, self.binding.ras.pid),
            )?;
            #[cfg(windows)]
            if let Some(protected) = &self.protected {
                for pid in listeners
                    .iter()
                    .map(|listener| listener.pid)
                    .collect::<BTreeSet<_>>()
                {
                    let row = b
                        .iter()
                        .find(|row| row.pid == pid)
                        .context("protected listener census absent")?;
                    KernelProcess::bind(row)?.require_job(&protected.job)?;
                }
            }
            Ok(listeners_owned)
        })();
        match result {
            Ok(ready) => Ok(ready),
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }

    #[cfg(windows)]
    fn protected_endpoint_censuses(&mut self, ports: &[u16]) -> Result<Option<OwnedCensusPair>> {
        if self.authenticated_boundary {
            return self
                .read_census_attestation(|runtime, _| runtime.bracketed_endpoint_censuses(ports));
        }
        self.bracketed_endpoint_censuses(ports)
    }

    #[cfg(windows)]
    fn bracketed_endpoint_censuses(&mut self, ports: &[u16]) -> Result<Option<OwnedCensusPair>> {
        let mut provider_retries = if self.authenticated_boundary { 1 } else { 2 };
        loop {
            self.startup_remaining()?;
            let before = self.startup_listener_snapshot(ports, "before first CIM")?;
            let Some(first) = self.startup_cim_snapshot(ports, &mut provider_retries)? else {
                continue;
            };
            let middle = self.startup_listener_snapshot(ports, "central bracket")?;
            let Some(second) = self.startup_cim_snapshot(ports, &mut provider_retries)? else {
                continue;
            };
            let after = self.startup_listener_snapshot(ports, "after second CIM")?;

            let mut transient =
                self.classify_startup_census("first CIM", &first.census, &before, &middle)?;
            transient.extend(self.classify_startup_census(
                "second CIM",
                &second.census,
                &middle,
                &after,
            )?);
            for listener in &middle.listeners {
                if owned_listener_row(&second.census, listener, "central bracket")?.is_none() {
                    if self.startup_helper_listener(&middle, listener)
                        && middle
                            .exited_before(&after, listener.pid)
                            .with_context(|| {
                                listener_failure(
                                    listener,
                                    "central bracket",
                                    "exit interval query failed",
                                )
                            })?
                    {
                        transient.insert(listener.pid);
                    } else {
                        return Err(listener_failure(
                            listener,
                            "central bracket",
                            "absent and no proved original exit",
                        )
                        .into());
                    }
                }
            }
            let stable = middle
                .listeners
                .iter()
                .filter(|listener| !transient.contains(&listener.pid))
                .cloned()
                .collect::<Vec<_>>();
            let ready =
                self.require_endpoint_pair(&first.census.owned, &stable, &second.census.owned)?;
            if self.only_auxiliary_dbda_transitions(&transient, &[&before, &middle, &after]) {
                middle.require_live("central bracket", &transient)?;
                after.require_live("second CIM", &transient)?;
                if stable
                    .iter()
                    .any(|listener| !after.listeners.contains(listener))
                {
                    self.startup_remaining()?;
                    continue;
                }
                self.startup_remaining()?;
                return Ok(ready.then(|| {
                    (
                        first.into_worker_rows(&transient),
                        second.into_worker_rows(&transient),
                    )
                }));
            }
            // No listener from either interrupted observation can authorize RAC.
            std::thread::sleep(Duration::from_millis(25).min(self.startup_remaining()?));
        }
    }

    #[cfg(windows)]
    fn classify_startup_census(
        &self,
        phase: &'static str,
        census: &ShutdownCensus,
        before: &listeners::Snapshot,
        after: &listeners::Snapshot,
    ) -> Result<BTreeSet<u32>> {
        let mut transient = BTreeSet::new();
        for listener in &after.listeners {
            if let Some(row) = owned_listener_row(census, listener, phase)? {
                after.require_identity(row).with_context(|| {
                    listener_failure(listener, phase, "retained image or birth mismatch")
                })?;
            } else if self.startup_helper_listener(after, listener)
                && after.born_since(before, listener.pid).with_context(|| {
                    listener_failure(listener, phase, "birth interval query failed")
                })?
            {
                transient.insert(listener.pid);
            } else {
                return Err(listener_failure(
                    listener,
                    phase,
                    "absent and no exact birth in observation interval",
                )
                .into());
            }
        }
        for listener in &before.listeners {
            if self.startup_helper_listener(before, listener)
                && before.exited_before(after, listener.pid).with_context(|| {
                    listener_failure(listener, phase, "exit interval query failed")
                })?
            {
                owned_listener_row(census, listener, phase)?;
                transient.insert(listener.pid);
            }
        }
        Ok(transient)
    }

    /// The already spawned anchor will be bound to the returned full CIM
    /// identity by the caller. No partially observed listener leaves this method.
    fn startup_anchor_census(
        &mut self,
        ports: &[u16],
        phase: &'static str,
    ) -> Result<Vec<CensusIdentity>> {
        #[cfg(windows)]
        if self.protected.is_some() {
            let result = (|| {
                let mut provider_retries = 2;
                loop {
                    self.startup_remaining()?;
                    let before = self.startup_listener_snapshot(ports, phase)?;
                    let Some(mut census) =
                        self.startup_cim_snapshot(ports, &mut provider_retries)?
                    else {
                        continue;
                    };
                    let after = self.startup_listener_snapshot(ports, phase)?;
                    let transient =
                        self.classify_startup_census(phase, &census.census, &before, &after)?;
                    if self.only_auxiliary_dbda_transitions(&transient, &[&before, &after]) {
                        after.require_live(phase, &transient)?;
                        self.startup_remaining()?;
                        census
                            .census
                            .owned
                            .retain(|row| !transient.contains(&row.pid));
                        return Ok(census.census.owned);
                    }
                    std::thread::sleep(Duration::from_millis(25).min(self.startup_remaining()?));
                }
            })();
            if result.is_err() {
                self.failed = true;
            }
            return result;
        }
        let _ = (ports, phase);
        self.census()
    }

    #[cfg(windows)]
    fn startup_cim_snapshot(
        &mut self,
        ports: &[u16],
        provider_retries: &mut usize,
    ) -> Result<Option<BracketCensus>> {
        let protected = self.protected.as_ref().context("protected owner missing")?;
        let image = self.options.platform_bin.join("dbda.exe");
        let pinned = self
            .anchor_tools
            .iter()
            .find(|tool| tool.path == image)
            .context("pinned startup helper absent")?;
        pinned.check()?;
        let tracker = listeners::HelperTracker::start(&protected.job, &image)?;
        let purpose = if self.authenticated_boundary {
            CensusPurpose::AuthenticatedBracket
        } else {
            CensusPurpose::StartupBracket
        };
        let census = self.collect_census(Some(ports), purpose);
        let helpers = tracker.finish()?;
        match census {
            Ok(census) => {
                self.startup_remaining()?;
                Ok(Some(BracketCensus { census, helpers }))
            }
            Err(mut error) => {
                if purpose == CensusPurpose::AuthenticatedBracket
                    && !self.failed
                    && is_measured_postauth_cim_failure(&error)
                {
                    // The surrounding authenticated read retries only the
                    // entire bracket under its original budget.
                    return Err(error);
                }
                let retry_provider =
                    purpose == CensusPurpose::StartupBracket && is_cim_snapshot_failure(&error);
                let exited_dbda = if let Some(CensusCollectorFailure::Incomplete {
                    pid,
                    birth: Some(birth),
                    provenance: Some(detail),
                    ..
                }) = error.downcast_mut::<CensusCollectorFailure>()
                {
                    let kernel = listeners::job_pid_diagnostic(
                        *pid,
                        *birth,
                        &self
                            .protected
                            .as_ref()
                            .context("protected owner missing")?
                            .job,
                    );
                    detail.kernel = Some(kernel.label());
                    // A short-lived dbda can exit between tracker samples. A
                    // birth-matched Job exit only permits a fresh census.
                    detail.image == CimImage::Dbda
                        && detail.selection == 2
                        && kernel == listeners::JobPidState::ExitedOriginal
                } else {
                    false
                };
                let retry_helper = !self.failed
                    && (exited_dbda
                        || if let Some((pid, birth)) = incomplete_selected_birth(&error) {
                            helpers.proved_exit(pid, birth)?
                        } else {
                            false
                        });
                if retry_helper {
                    // Proven helper exits share the phase deadline, not the
                    // retry allowance for an unclassified CIM provider error.
                    let remaining = self
                        .startup_remaining()
                        .map_err(|deadline| error.context(deadline))?;
                    std::thread::sleep(remaining.min(Duration::from_millis(75)));
                    Ok(None)
                } else if !self.failed && retry_provider && *provider_retries > 0 {
                    *provider_retries -= 1;
                    self.startup_remaining()
                        .map_err(|deadline| error.context(deadline))?;
                    Ok(None)
                } else {
                    self.failed = true;
                    Err(error)
                }
            }
        }
    }

    #[cfg(windows)]
    fn startup_listener_snapshot(
        &self,
        ports: &[u16],
        phase: &'static str,
    ) -> Result<listeners::Snapshot> {
        let protected = self.protected.as_ref().context("protected owner missing")?;
        let pinned = self
            .anchor_tools
            .iter()
            .map(|tool| tool.path.as_path())
            .collect::<Vec<_>>();
        for attempt in 0..=2 {
            self.startup_remaining()?;
            match listeners::Snapshot::capture(ports, &protected.job, &pinned, phase) {
                Ok(snapshot) => return Ok(snapshot),
                Err(error) if attempt < 2 && error.is::<listeners::ListenerSnapshotChanged>() => {}
                Err(error)
                    if attempt < 2
                        && listeners::abandoned_listener_sample(
                            &error,
                            ports,
                            self.startup_remaining()?.min(Duration::from_secs(2)),
                        )? =>
                {
                    // This sample has no retained owner identity and grants
                    // no authority. All returned rows come from a fresh sample.
                }
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("protected listener capture {phase}"));
                }
            }
        }
        unreachable!("the last listener sample returns a result")
    }

    #[cfg(windows)]
    fn startup_helper_listener(&self, snapshot: &listeners::Snapshot, listener: &Listener) -> bool {
        if listener.port == self.options.cluster_port {
            return snapshot
                .owner_image_matches(listener.pid, &self.options.platform_bin.join("rmngr.exe"));
        }
        (self.options.worker_first..=self.options.worker_last).contains(&listener.port)
            && ["rphost.exe", "dbda.exe"].iter().any(|name| {
                snapshot.owner_image_matches(listener.pid, &self.options.platform_bin.join(name))
            })
    }

    #[cfg(windows)]
    fn only_auxiliary_dbda_transitions(
        &self,
        transient: &BTreeSet<u32>,
        snapshots: &[&listeners::Snapshot],
    ) -> bool {
        // These are already attributed transitions from the bracketing
        // snapshots. A dbda worker-range socket is never used to bind an
        // anchor or authorize an administrative command. Other processes
        // and ports must remain stable.
        let image = self.options.platform_bin.join("dbda.exe");
        snapshots.iter().all(|snapshot| {
            snapshot.listeners.iter().all(|listener| {
                !transient.contains(&listener.pid)
                    || ((self.options.worker_first..=self.options.worker_last)
                        .contains(&listener.port)
                        && snapshot.owner_image_matches(listener.pid, &image))
            })
        })
    }

    fn rac(&mut self, argv: Vec<String>, agent_auth: bool, authenticated: bool) -> Result<String> {
        self.require_private_endpoint()?;
        self.rac_on_checked_endpoint(argv, agent_auth, authenticated)
    }

    fn rac_on_checked_endpoint(
        &mut self,
        mut argv: Vec<String>,
        agent_auth: bool,
        authenticated: bool,
    ) -> Result<String> {
        if authenticated {
            let prefix = if agent_auth { "agent" } else { "cluster" };
            argv.extend([
                format!("--{prefix}-user={}", self.administrator),
                format!("--{prefix}-pwd={}", self.password),
            ]);
        }
        argv.push(format!("localhost:{}", self.options.ras_port));
        let tool = self.rac.clone();
        // Never propagate native text containing credentials or command lines.
        self.execute(&tool, &argv, super::command::strict_text)
    }

    fn exact_startup_worker(&self, worker: Option<&WorkingProcess>) -> bool {
        #[cfg(windows)]
        if let Some(protected) = &self.protected {
            return worker.zip(protected.early_worker.as_ref()).is_some_and(
                |((_, identity), original)| {
                    *identity == original.identity
                        && original.has_exited().is_ok_and(|exited| !exited)
                },
            );
        }
        worker.is_none()
    }

    fn spawn_anchor(&mut self, agent: bool, path: &Path, args: &[String]) -> Result<()> {
        #[cfg(windows)]
        let deadline = self
            .startup_deadline
            .context("managed startup deadline missing")?;
        let child = if agent {
            &mut self.agent
        } else {
            &mut self.ras
        };
        #[cfg(windows)]
        if let Some(protected) = &self.protected {
            *child = Some(OriginalChild::spawn_suspended(
                path,
                args,
                Some(&self.binding.root),
            )?);
            return child
                .as_mut()
                .context("missing original anchor")?
                .start_in_job(&protected.job, deadline);
        }
        *child = Some(OriginalChild::spawn(path, args)?);
        Ok(())
    }

    #[cfg(windows)]
    fn bind_pre_admin_worker(&mut self, journal: &mut Journal) -> Result<()> {
        let ports: Vec<_> = [
            self.options.agent_port,
            self.options.cluster_port,
            self.options.ras_port,
        ]
        .into_iter()
        .chain(self.options.worker_first..=self.options.worker_last)
        .collect();
        let rows = self.startup_anchor_census(&ports, "default worker census")?;
        let workers = self
            .descendants(&rows)?
            .into_iter()
            .filter(|row| {
                row.executable
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case("rphost.exe"))
            })
            .collect::<Vec<_>>();
        let [worker] = workers.as_slice() else {
            bail!("managed 2342 requires one original default working process")
        };
        let protected = self
            .protected
            .as_mut()
            .context("protected managed startup missing")?;
        protected.network.verify()?;
        require_working_image(
            worker,
            &self.options.platform_bin.join("rphost.exe"),
            self.binding.agent.birth_100ns,
        )?;
        let handle = KernelProcess::bind(worker)?;
        handle.require_current(worker)?;
        handle.require_job(&protected.job)?;
        journal.append("protected_default_worker_bound", &handle.identity)?;
        protected.early_worker = Some(handle);
        Ok(())
    }

    fn bootstrap(&mut self, journal: &mut Journal, deadline: Instant) -> Result<()> {
        self.startup_remaining()?;
        let ports: Vec<_> = [
            self.options.agent_port,
            self.options.cluster_port,
            self.options.ras_port,
        ]
        .into_iter()
        .chain(self.options.worker_first..=self.options.worker_last)
        .collect();
        let port_list = ports
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let raw = self.shell(format!("$ErrorActionPreference='Stop'; if(@(Get-NetTCPConnection -State Listen -ErrorAction Stop | Where-Object {{ $_.LocalPort -in @({port_list}) }}).Count) {{throw 'private ports occupied'}}; 'EMPTY'"))?;
        if raw.trim() != "EMPTY" {
            bail!("fresh private ports not proved");
        }
        journal.append("agent_spawn_intent", self.binding.root.to_string_lossy())?;
        let agent = Tool::pin(self.options.platform_bin.join("ragent.exe"))?;
        self.startup_remaining()?;
        self.spawn_anchor(
            true,
            &agent.path,
            &[
                "-agent".into(),
                "-port".into(),
                self.options.agent_port.to_string(),
                "-regport".into(),
                self.options.cluster_port.to_string(),
                "-range".into(),
                format!("{}:{}", self.options.worker_first, self.options.worker_last),
                "-d".into(),
                self.binding
                    .root
                    .join("srvinfo")
                    .to_string_lossy()
                    .into_owned(),
            ],
        )?;
        self.anchor_tools.push(agent);
        let rows = self.startup_anchor_census(&ports, "spawned agent census")?;
        let anchor = self
            .agent
            .as_mut()
            .context("agent original handle absent")?;
        let row = rows
            .iter()
            .find(|p| p.pid == anchor.pid())
            .context("spawned agent census absent")?;
        self.binding.agent = anchor.bind_census(row)?;
        journal.append("agent_spawn_confirmed", &self.binding.agent)?;
        journal.append("ras_spawn_intent", self.binding.root.to_string_lossy())?;
        let ras = Tool::pin(self.options.platform_bin.join("ras.exe"))?;
        self.startup_remaining()?;
        self.spawn_anchor(
            false,
            &ras.path,
            &[
                "cluster".into(),
                format!("--port={}", self.options.ras_port),
                format!("localhost:{}", self.options.agent_port),
            ],
        )?;
        self.anchor_tools.push(ras);
        let rows = self.startup_anchor_census(&ports, "spawned RAS census")?;
        let anchor = self.ras.as_mut().context("RAS original handle absent")?;
        let row = rows
            .iter()
            .find(|p| p.pid == anchor.pid())
            .context("spawned RAS census absent")?;
        self.binding.ras = anchor.bind_census(row)?;
        journal.append("ras_spawn_confirmed", &self.binding.ras)?;
        #[cfg(windows)]
        if let Some(protected) = &self.protected {
            // 2342 starts its default worker asynchronously. Wait for its own
            // socket before the first full census: its PID can otherwise be
            // born between the CIM sample and the kernel listener sample.
            // This read-only wait gives no authority for a RAC command.
            let ports: Vec<_> = (self.options.worker_first..=self.options.worker_last).collect();
            let image = self.options.platform_bin.join("rphost.exe");
            loop {
                self.startup_remaining()?;
                if listeners::has_job_image(&ports, &protected.job, &image)? {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        // Bounded startup only retries read-only version probes, never writes.
        loop {
            match self.rac(vec!["agent".into(), "version".into()], false, false) {
                Ok(build)
                    if crate::mssql_platform_profile::parse_rac_agent_build(&build).is_ok_and(
                        |build| self.profile.id().strip_prefix("platform-") == Some(build.as_str()),
                    ) =>
                {
                    self.startup_remaining()?;
                    break;
                }
                Err(error) if self.failed || Instant::now() >= deadline => return Err(error),
                Ok(_) if Instant::now() >= deadline => {
                    bail!("managed agent startup/profile unproved")
                }
                _ => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        let clusters = blocks(&self.rac(vec!["cluster".into(), "list".into()], false, false)?)?;
        if clusters.len() != 1 {
            bail!("fresh managed cluster count must be exactly one");
        }
        self.binding.cluster =
            Uuid::parse_str(clusters[0].get("cluster").context("cluster UUID absent")?)?;
        if self.binding.cluster.is_nil() {
            bail!("nil managed cluster");
        }
        journal.append("cluster_confirmed", self.binding.cluster.to_string())?;
        #[cfg(windows)]
        if self.protected.is_some() {
            self.bind_pre_admin_worker(journal)?;
        }
        journal.append("agent_admin_intent", &self.administrator)?;
        self.rac(
            vec![
                "agent".into(),
                "admin".into(),
                "register".into(),
                format!("--name={}", self.administrator),
                format!("--pwd={}", self.password),
                "--auth=pwd".into(),
            ],
            true,
            false,
        )?;
        journal.append("agent_admin_confirmed", &self.administrator)?;
        journal.append("cluster_admin_intent", &self.administrator)?;
        self.rac(
            vec![
                "cluster".into(),
                "admin".into(),
                "register".into(),
                format!("--cluster={}", self.binding.cluster),
                format!("--name={}", self.administrator),
                format!("--pwd={}", self.password),
                "--auth=pwd".into(),
            ],
            false,
            false,
        )?;
        journal.append("cluster_admin_confirmed", &self.administrator)?;
        self.require_admins()?;
        self.challenge_authentication(journal)?;
        #[cfg(windows)]
        if let Some(protected) = &self.protected {
            protected.network.verify()?;
            // The owned Job and effective filters preceded the spawning anchor.
            // Its born-in-Job default worker must still be the same original.
            self.barrier_filetime = self.binding.agent.birth_100ns;
            return Ok(());
        }
        // Pre-barrier workers cannot acquire positive lifetime authority.
        let rows = self.census()?;
        if self.descendants(&rows)?.iter().any(|p| {
            p.executable
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("rphost.exe"))
        }) {
            bail!("pre-authentication working process exists; history cannot be inferred");
        }
        self.barrier_filetime = SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_nanos()
            .checked_div(100)
            .context("barrier clock")? as u64
            + 116444736000000000;
        Ok(())
    }

    fn require_admins(&mut self) -> Result<()> {
        for agent in [true, false] {
            let mut args = vec![
                if agent {
                    "agent".into()
                } else {
                    "cluster".into()
                },
                "admin".into(),
                "list".into(),
            ];
            if !agent {
                args.push(format!("--cluster={}", self.binding.cluster));
            }
            let admins = blocks(&self.rac(args, agent, true)?)?;
            if admins.len() != 1
                || admins[0].get("name") != Some(&self.administrator)
                || admins[0].get("auth").map(String::as_str) != Some("pwd")
                || admins[0].get("os-user").is_some_and(|v| !v.is_empty())
            {
                bail!("exact password-only managed administration not proved");
            }
        }
        Ok(())
    }

    fn challenge_authentication(&mut self, journal: &mut Journal) -> Result<()> {
        let plan = authentication::Plan::new(&self.administrator, self.binding.cluster)?;
        authentication::verify(
            &mut NativeAdminIo {
                runtime: self,
                journal,
                plan: &plan,
                wrong_password: format!("{}{}", Uuid::new_v4(), Uuid::new_v4()),
                throwaway_password: format!("{}{}", Uuid::new_v4(), Uuid::new_v4()),
            },
            &plan,
        )?;
        self.authenticated_boundary = true;
        Ok(())
    }

    fn descendants<'a>(&self, rows: &'a [CensusIdentity]) -> Result<Vec<&'a CensusIdentity>> {
        let admitted = census_descendant_pids(
            rows,
            BTreeSet::from([self.binding.agent.pid, self.binding.ras.pid]),
        );
        let result: Vec<_> = rows.iter().filter(|p| admitted.contains(&p.pid)).collect();
        if result.len() > 64 {
            bail!("managed descendant bound");
        }
        Ok(result)
    }
}

struct NativeAdminIo<'a> {
    runtime: &'a mut NativeRuntime,
    journal: &'a mut Journal,
    plan: &'a authentication::Plan,
    wrong_password: String,
    throwaway_password: String,
}

impl authentication::Io for NativeAdminIo<'_> {
    fn inventory(
        &mut self,
        family: AdminFamily,
        allowed: &[&str],
    ) -> Result<authentication::Inventory> {
        let mut args = vec![family.name().into(), "admin".into(), "list".into()];
        if !family.is_agent() {
            args.push(format!("--cluster={}", self.runtime.binding.cluster));
        }
        let raw = self.runtime.rac(args, family.is_agent(), true)?;
        if raw.len() > 65536 {
            bail!("bounded authenticated admin inventory required");
        }
        authentication::Inventory::from_rows(blocks(&raw)?, allowed)
    }
    fn mutation(
        &mut self,
        family: AdminFamily,
        challenge: AdminCredentials,
        action: AdminAction,
        credentials: AdminCredentials,
    ) -> Result<authentication::Receipt> {
        let mut argv = self.plan.mutation_arguments(
            family,
            challenge,
            action,
            credentials,
            [
                &self.runtime.password,
                &self.wrong_password,
                &self.throwaway_password,
            ],
        );
        argv.push(format!("localhost:{}", self.runtime.options.ras_port));
        self.runtime.require_private_endpoint()?;
        let tool = self.runtime.rac.clone();
        self.runtime
            .execute(&tool, &argv, |(exit, stdout, stderr)| {
                Ok(authentication::Receipt {
                    exit,
                    stdout,
                    stderr,
                })
            })
    }
    fn record(&mut self, event: &'static str, value: serde_json::Value) -> Result<()> {
        self.journal.append(event, value)
    }
    fn denial_is_measured(
        &self,
        family: AdminFamily,
        kind: AdminCredentials,
        receipt: &authentication::Receipt,
    ) -> bool {
        let fingerprint = DenialFingerprint {
            family,
            kind,
            exit: receipt.exit,
            stdout: format!("{:X}", Sha256::digest(&receipt.stdout)),
            stderr: format!("{:X}", Sha256::digest(&receipt.stderr)),
        };
        // The creator pins every executable of this profile before launching 1C.
        self.runtime.profile == MssqlNativePlatformProfile::Platform8_3_27_2342
            && measured_denial_2342(&fingerprint)
    }
}

#[derive(Debug)]
struct ShutdownMembershipChanged;

impl std::fmt::Display for ShutdownMembershipChanged {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("shutdown process set changed between observations")
    }
}

impl std::error::Error for ShutdownMembershipChanged {}

#[derive(Debug)]
struct ShutdownHandleBinding {
    pid: u32,
    code: Option<i32>,
}

impl std::fmt::Display for ShutdownHandleBinding {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "cold descendant handle for PID {} unproved", self.pid)?;
        if let Some(code) = self.code {
            write!(out, " (Win32 code {code})")?;
        }
        Ok(())
    }
}

impl std::error::Error for ShutdownHandleBinding {}

fn is_shutdown_helper(row: &CensusIdentity, binding: &LifetimeBinding, platform: &Path) -> bool {
    row.parent == binding.agent.pid
        && row
            .executable
            .to_string_lossy()
            .eq_ignore_ascii_case(&platform.join("dbda.exe").to_string_lossy())
}

fn require_shutdown_graph(
    first: &[&CensusIdentity],
    second: &[&CensusIdentity],
    platform: &Path,
    console: &Path,
    binding: &LifetimeBinding,
) -> Result<()> {
    if !(2..=64).contains(&first.len()) || !(2..=64).contains(&second.len()) {
        bail!("complete bounded original shutdown graph required");
    }
    if first.len() != second.len() {
        return Err(ShutdownMembershipChanged.into());
    }
    for row in second {
        let old = first
            .iter()
            .find(|old| old.pid == row.pid)
            .ok_or(ShutdownMembershipChanged)?;
        if row.parent != old.parent
            || row.birth_filetime != old.birth_filetime
            || row.command != old.command
            || row.executable != old.executable
            || row.command.is_empty()
            || row.birth_filetime == 0
        {
            bail!("shutdown graph full identity drift");
        }
        let image = row
            .executable
            .file_name()
            .context("shutdown image absent")?
            .to_string_lossy();
        let server_image = [
            "ragent.exe",
            "ras.exe",
            "rmngr.exe",
            "rphost.exe",
            "dbda.exe",
        ]
        .iter()
        .any(|name| image.eq_ignore_ascii_case(name))
            && row
                .executable
                .to_string_lossy()
                .eq_ignore_ascii_case(&platform.join(image.as_ref()).to_string_lossy());
        let lifecycle_console = image.eq_ignore_ascii_case("conhost.exe")
            && console.is_absolute()
            && row
                .executable
                .to_string_lossy()
                .eq_ignore_ascii_case(&console.to_string_lossy());
        if !server_image && !lifecycle_console {
            bail!("unknown shutdown descendant executable; no signal");
        }
        if row.pid != binding.agent.pid && row.pid != binding.ras.pid {
            let parent = second
                .iter()
                .find(|p| p.pid == row.parent)
                .context("shutdown descendant parent outside retained graph")?;
            if row.pid == row.parent || parent.birth_filetime > row.birth_filetime {
                bail!("shutdown descendant genesis unproved");
            }
        }
    }
    for expected in [&binding.agent, &binding.ras] {
        let row = second
            .iter()
            .find(|row| row.pid == expected.pid)
            .context("shutdown anchor missing")?;
        require_shutdown_identity(row, expected)?;
    }
    Ok(())
}

fn require_shutdown_identity(row: &CensusIdentity, expected: &ProcessIdentity) -> Result<()> {
    if row.pid != expected.pid
        || row.parent != expected.parent
        || row.birth_filetime > expected.birth_100ns
        || expected.birth_100ns
            > row
                .birth_filetime
                .checked_add(9)
                .context("shutdown birth interval overflow")?
        || !row
            .executable
            .to_string_lossy()
            .eq_ignore_ascii_case(&expected.executable.to_string_lossy())
        || format!("{:X}", Sha256::digest(row.command.as_bytes())) != expected.command_sha256
    {
        bail!("original shutdown anchor identity drift");
    }
    Ok(())
}

fn parse_rac_workers(text: &str) -> Result<Vec<RacWorker>> {
    parse_rac_worker_rows(&blocks(text)?)
}

fn parse_rac_worker_rows(rows: &[BTreeMap<String, String>]) -> Result<Vec<RacWorker>> {
    rows.iter()
        .map(|row| {
            let id = Uuid::parse_str(row.get("process").context("working UUID missing")?)?;
            let pid = row.get("pid").context("working PID missing")?.parse()?;
            if id.is_nil() || pid == 0 {
                bail!("managed working process UUID or PID missing");
            }
            Ok((id, pid))
        })
        .collect()
}

fn attribute_worker_appearance(
    original: RacWorker,
    appeared_pid: u32,
    workers: Vec<RacWorker>,
    refresh: impl FnOnce() -> Result<Vec<RacWorker>>,
) -> Result<Vec<RacWorker>> {
    let has_appeared_worker = |rows: &[RacWorker]| -> Result<bool> {
        let (mut original_seen, mut appeared_seen) = (false, false);
        for &row in rows {
            let seen = if row == original {
                &mut original_seen
            } else if row.0 != original.0 && row.1 == appeared_pid {
                &mut appeared_seen
            } else {
                bail!("unattributed managed worker in authenticated RAC process inventory");
            };
            if *seen {
                bail!("duplicate managed worker in authenticated RAC process inventory");
            }
            *seen = true;
        }
        Ok(appeared_seen)
    };
    if has_appeared_worker(&workers)? {
        return Ok(workers);
    }
    // The pinned descendant can appear after the bracketing RAC read. Only an
    // authenticated refresh attributing that one PID permits another census.
    let refreshed = refresh()?;
    if !has_appeared_worker(&refreshed)? {
        bail!("new managed descendant is absent from the refreshed authenticated RAC inventory");
    }
    Ok(refreshed)
}

fn await_replacement(
    deadline: Instant,
    original: &WorkingProcess,
    mut observe: impl FnMut() -> Result<(WorkerObservation, bool)>,
) -> Result<Observation> {
    let remaining = || {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|duration| !duration.is_zero())
            .context("handoff command returned but replacement not proved before deadline")
    };
    let mut candidate = None;
    loop {
        remaining()?;
        let (mut observed, original_exited) = match observe() {
            Err(error) if error.is::<inventory::UnclassifiedNilConnection>() => {
                // RAC can briefly report an incomplete connection during the
                // handoff. Discard the whole sample without admitting it.
                std::thread::sleep(Duration::from_millis(100).min(remaining()?));
                continue;
            }
            result => result?,
        };
        remaining()?;
        if replacement_confirmed(original, &observed.workers, original_exited, &mut candidate)?
            && observed.stable_census
        {
            observed.observation.worker = candidate;
            return Ok(observed.observation);
        }
        std::thread::sleep(Duration::from_millis(100).min(remaining()?));
    }
}

fn replacement_confirmed(
    original: &WorkingProcess,
    workers: &[WorkingProcess],
    original_exited: bool,
    candidate: &mut Option<WorkingProcess>,
) -> Result<bool> {
    let mut old = false;
    let mut new = None;
    for worker in workers {
        if worker == original {
            if old {
                bail!("managed original worker inventory conflicts with its handle");
            }
            old = true;
        } else {
            if new.is_some()
                || worker.0 == original.0
                || worker.1.pid == original.1.pid
                || worker.1.birth_100ns <= original.1.birth_100ns
            {
                bail!("managed replacement worker identity is ambiguous");
            }
            new = Some(worker);
        }
    }
    if let Some(previous) = candidate.as_ref() {
        if new != Some(previous) {
            bail!("managed replacement worker changed during handoff");
        }
    } else {
        *candidate = new.cloned();
    }
    Ok(new.is_some() && !old && original_exited)
}

fn require_sole_target_inventory(
    observation: &Observation,
    binding: &LifetimeBinding,
    retained: &BTreeSet<Uuid>,
) -> Result<()> {
    let sole = BTreeSet::from([binding.infobase]);
    if binding.infobase.is_nil()
        || observation.binding != *binding
        || retained != &sole
        || observation.registrations != sole
        || observation.loaded != sole
        || !observation.password_only_admins_exact
        || !observation.authenticated_inventory_exact
        || !observation.lease_original_handle_exact
        || observation.unknown_administration
    {
        bail!("fresh sole target/history/administration changed; no signal");
    }
    Ok(())
}

fn retire_after_preflight<T>(
    runtime: &mut T,
    deadline: Instant,
    now: impl Fn() -> Instant,
    preflight: impl FnOnce(&mut T) -> Result<()>,
    dispatch: impl FnOnce(&mut T) -> Result<()>,
) -> Result<()> {
    anyhow::ensure!(now() < deadline, "managed child deadline; no signal sent");
    preflight(runtime)?;
    anyhow::ensure!(now() < deadline, "managed child deadline; no signal sent");
    dispatch(runtime)
}

fn phase_deadline(outer: Option<Instant>, now: Instant, cap: Duration) -> Result<Instant> {
    let own = now
        .checked_add(cap)
        .context("managed operation phase deadline overflow")?;
    let deadline = outer.map_or(own, |outer| outer.min(own));
    remaining_budget(Some(deadline), now, cap)?;
    Ok(deadline)
}

fn remaining_budget(
    deadline: Option<Instant>,
    now: Instant,
    ordinary: Duration,
) -> Result<Duration> {
    match deadline {
        Some(deadline) => deadline
            .checked_duration_since(now)
            .filter(|value| !value.is_zero())
            .context("managed startup deadline expired; no admission or next command"),
        None => Ok(ordinary),
    }
}

fn require_working_image(row: &CensusIdentity, expected: &Path, barrier: u64) -> Result<()> {
    // RAC can expose a worker before it has a selected TCP listener. Listener
    // ownership is therefore not an executable check for this PID.
    if row.birth_filetime <= barrier
        || !row.executable.is_absolute()
        || !expected.is_absolute()
        || !row
            .executable
            .to_string_lossy()
            .eq_ignore_ascii_case(&expected.to_string_lossy())
    {
        bail!(
            "working executable differs from original pinned platform or predates authentication barrier"
        );
    }
    Ok(())
}

#[derive(Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Listener {
    port: u16,
    pid: u32,
}

#[derive(Debug)]
struct ListenerFailure {
    pid: u32,
    port: u16,
    phase: &'static str,
    reason: &'static str,
}

impl std::fmt::Display for ListenerFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "protected listener PID {} port {} during {}: {}",
            self.pid, self.port, self.phase, self.reason
        )
    }
}

impl std::error::Error for ListenerFailure {}

const SHUTDOWN_LISTENER_PHASE: &str = "CIM/TCP census";
const SHUTDOWN_LISTENER_MISSING: &str = "absent from the process snapshot";

fn missing_shutdown_listener_pid(error: &anyhow::Error) -> Option<u32> {
    let failure = error.downcast_ref::<ListenerFailure>()?;
    (failure.phase == SHUTDOWN_LISTENER_PHASE && failure.reason == SHUTDOWN_LISTENER_MISSING)
        .then_some(failure.pid)
}

fn listener_failure(
    listener: &Listener,
    phase: &'static str,
    reason: &'static str,
) -> ListenerFailure {
    ListenerFailure {
        pid: listener.pid,
        port: listener.port,
        phase,
        reason,
    }
}

#[cfg(windows)]
fn owned_listener_row<'a>(
    census: &'a ShutdownCensus,
    listener: &Listener,
    phase: &'static str,
) -> Result<Option<&'a CensusIdentity>> {
    if listener.pid == census.observer.identity.pid
        || census.foreign.iter().any(|row| row.pid == listener.pid)
    {
        return Err(listener_failure(listener, phase, "observer or foreign process").into());
    }
    Ok(census.owned.iter().find(|row| row.pid == listener.pid))
}

#[allow(clippy::too_many_arguments)]
fn listener_authority(
    listeners: &[Listener],
    first: &[&CensusIdentity],
    second: &[&CensusIdentity],
    platform: &Path,
    root: &Path,
    census_a: &[CensusIdentity],
    census_b: &[CensusIdentity],
    agent: (u16, u32),
    ras: (u16, u32),
) -> Result<bool> {
    if listeners.len() > 512 {
        bail!("managed listener inventory bound");
    }
    let root_marker = root.to_string_lossy().to_ascii_lowercase();
    for (snapshot, descendants) in [(census_a, first), (census_b, second)] {
        for row in snapshot {
            if row.command.to_ascii_lowercase().contains(&root_marker)
                && !descendants.iter().any(|process| process.pid == row.pid)
            {
                bail!("foreign process names managed root");
            }
        }
    }
    for listener in listeners {
        let a = first
            .iter()
            .find(|r| r.pid == listener.pid)
            .with_context(|| {
                listener_failure(listener, "central first CIM", "foreign or missing process")
            })?;
        let b = second
            .iter()
            .find(|r| r.pid == listener.pid)
            .with_context(|| {
                listener_failure(listener, "central second CIM", "foreign or missing process")
            })?;
        if a.parent != b.parent
            || a.birth_filetime != b.birth_filetime
            || a.executable != b.executable
            || a.command != b.command
        {
            bail!("listener identity changed between censuses");
        }
        let name = a
            .executable
            .file_name()
            .context("listener executable absent")?
            .to_string_lossy();
        if ![
            "ragent.exe",
            "ras.exe",
            "rmngr.exe",
            "rphost.exe",
            "dbda.exe",
        ]
        .iter()
        .any(|known| name.eq_ignore_ascii_case(known))
            || !a
                .executable
                .to_string_lossy()
                .eq_ignore_ascii_case(&platform.join(name.as_ref()).to_string_lossy())
        {
            bail!("listener executable is outside exact owned platform");
        }
        for (port, pid) in [agent, ras] {
            if listener.port == port && listener.pid != pid {
                bail!("private endpoint listener belongs to another process");
            }
        }
    }
    Ok([agent, ras]
        .iter()
        .all(|(port, pid)| listeners.iter().any(|l| l.port == *port && l.pid == *pid)))
}

#[derive(Debug, PartialEq, Eq)]
struct DenialFingerprint {
    family: AdminFamily,
    kind: AdminCredentials,
    exit: i32,
    stdout: String,
    stderr: String,
}

fn measured_denial_2342(observed: &DenialFingerprint) -> bool {
    // See the four registration controls in issue409-worker-current.md.
    // NativeAdminIo independently requires authenticated readback after each write.
    let stderr = match (observed.family, observed.kind) {
        (_, AdminCredentials::Correct) => return false,
        (AdminFamily::Agent, AdminCredentials::ImplicitOs) => [
            "CE06CEF451324DD69E2563A5A1E87CC13B5ADBE8DA5406E730FDBE45736E309B",
            "58A3EF613C80182B2E468C76B9EBE6B7E17480C794C36F53EB003755780637B6",
        ],
        (_, AdminCredentials::WrongPassword)
        | (AdminFamily::Cluster, AdminCredentials::ImplicitOs) => [
            "FF4DEF87D95357DEB3C3932A6754976DE8ABDEADDB8324ED7F54D76AA1401705",
            "6A7838CBFAF0A818F66895A5D9D9EFBE9B5446A4D9EB130A181D04EB84714030",
        ],
    };
    observed.exit == -1
        && observed.stdout == "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855"
        && stderr.contains(&observed.stderr.as_str())
}

fn blocks(text: &str) -> Result<Vec<BTreeMap<String, String>>> {
    let mut result = Vec::new();
    let mut record = BTreeMap::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if !record.is_empty() {
                result.push(std::mem::take(&mut record));
            }
            continue;
        }
        let (key, value) = line
            .split_once(':')
            .context("managed RAC inventory line unparsed")?;
        let key = key.trim();
        if key.is_empty()
            || record
                .insert(key.to_owned(), value.trim().to_owned())
                .is_some()
        {
            bail!("managed RAC duplicate field");
        }
    }
    if !record.is_empty() {
        result.push(record);
    }
    if result.len() > 128 {
        bail!("managed RAC inventory count bound");
    }
    Ok(result)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn managed_2342_image_check_is_scoped_to_exact_name_and_bytes() {
        let rac = "EE7288366464F80DB42E01A3688240485F04725BE82F8A026FA9E735E8D731C8";
        assert!(require_measured_2342_image("rac.exe", rac).is_ok());
        assert!(require_measured_2342_image("ras.exe", rac).is_err());
        assert!(require_measured_2342_image("rac.exe", &"0".repeat(64)).is_err());
        assert!(require_measured_2342_image("foreign.exe", rac).is_err());
    }

    fn handoff_worker(pid: u32) -> WorkingProcess {
        (
            Uuid::from_u128(u128::from(pid)),
            ProcessIdentity {
                pid,
                parent: 1,
                birth_100ns: u64::from(pid),
                executable: std::env::temp_dir().join("rphost.exe"),
                command_sha256: "a".repeat(64),
            },
        )
    }

    #[test]
    fn new_worker_after_rac_snapshot_requires_exact_authenticated_refresh() {
        let old = (Uuid::from_u128(2), 2);
        let new = (Uuid::from_u128(3), 3);
        let foreign = (Uuid::from_u128(4), 4);
        let mut refreshes = 0;
        let read = attribute_worker_appearance(old, new.1, vec![old], || {
            refreshes += 1;
            Ok(vec![old, new])
        })
        .unwrap();
        assert_eq!(read, vec![old, new]);
        assert_eq!(refreshes, 1);
        let read = attribute_worker_appearance(old, new.1, vec![new], || {
            panic!("previously attributed PID needs no refresh")
        })
        .unwrap();
        assert_eq!(read, vec![new]);
        assert!(
            attribute_worker_appearance(old, new.1, vec![foreign], || {
                panic!("foreign worker must not be hidden by refresh")
            })
            .is_err()
        );
        for invalid in [
            vec![old],
            vec![old, new, foreign],
            vec![new, new],
            vec![(old.0, new.1)],
        ] {
            assert!(attribute_worker_appearance(old, new.1, vec![old], || Ok(invalid)).is_err());
        }
    }

    #[test]
    fn replacement_wait_requires_single_stable_new_worker_and_original_exit() {
        let old = handoff_worker(2);
        let new = handoff_worker(3);
        let mut candidate = None;
        assert!(
            !replacement_confirmed(&old, std::slice::from_ref(&old), false, &mut candidate)
                .unwrap()
        );
        assert!(!replacement_confirmed(&old, &[], false, &mut candidate).unwrap());
        assert!(
            !replacement_confirmed(&old, &[old.clone(), new.clone()], false, &mut candidate)
                .unwrap()
        );
        assert!(
            !replacement_confirmed(&old, std::slice::from_ref(&new), false, &mut candidate)
                .unwrap()
        );
        assert!(
            !replacement_confirmed(&old, &[old.clone(), new.clone()], true, &mut candidate)
                .unwrap()
        );
        assert!(
            replacement_confirmed(&old, std::slice::from_ref(&new), true, &mut candidate).unwrap()
        );
        assert_eq!(candidate, Some(new));
    }

    #[test]
    fn replacement_wait_refuses_ambiguous_or_drifting_worker() {
        let old = handoff_worker(2);
        let new = handoff_worker(3);
        let other = handoff_worker(4);
        assert!(
            replacement_confirmed(&old, &[new.clone(), other.clone()], false, &mut None).is_err()
        );
        let reused_uuid = (old.0, new.1.clone());
        assert!(replacement_confirmed(&old, &[reused_uuid], true, &mut None).is_err());
        let reused_pid = (new.0, old.1.clone());
        assert!(replacement_confirmed(&old, &[reused_pid], true, &mut None).is_err());
        assert!(replacement_confirmed(&old, &[other], true, &mut Some(new.clone())).is_err());
        assert!(replacement_confirmed(&old, &[], true, &mut Some(new)).is_err());
        assert!(replacement_confirmed(&old, &[old.clone(), old.clone()], true, &mut None).is_err());
    }

    #[test]
    fn replacement_wait_refuses_expired_deadline_and_observation_errors() {
        let old = handoff_worker(2);
        let expired = await_replacement(Instant::now(), &old, || panic!("late observation"));
        assert!(expired.unwrap_err().to_string().contains("before deadline"));
        let mut calls = 0;
        let lost = await_replacement(Instant::now() + Duration::from_secs(5), &old, || {
            calls += 1;
            bail!("authority lost");
        });
        assert_eq!(lost.unwrap_err().to_string(), "authority lost");
        assert_eq!(calls, 1);
    }

    #[test]
    fn replacement_wait_rereads_after_an_attributed_census_transition() {
        let old = handoff_worker(2);
        let new = handoff_worker(3);
        let mut samples = [Some(false), None, Some(true)].into_iter();
        let binding = LifetimeBinding {
            nonce: Uuid::new_v4(),
            root: std::env::temp_dir(),
            cluster: Uuid::new_v4(),
            infobase: Uuid::new_v4(),
            database: "one".into(),
            agent: handoff_worker(10).1,
            ras: handoff_worker(11).1,
        };
        let observed = await_replacement(Instant::now() + Duration::from_secs(5), &old, || {
            let Some(stable_census) = samples.next().expect("at most three observations") else {
                return Err(inventory::UnclassifiedNilConnection.into());
            };
            Ok((
                WorkerObservation {
                    observation: Observation {
                        binding: binding.clone(),
                        registrations: BTreeSet::from([binding.infobase]),
                        loaded: BTreeSet::from([binding.infobase]),
                        worker: None,
                        password_only_admins_exact: true,
                        authenticated_inventory_exact: true,
                        lease_original_handle_exact: true,
                        unknown_administration: false,
                    },
                    workers: vec![new.clone()],
                    stable_census,
                    #[cfg(windows)]
                    registration_rows: Vec::new(),
                    #[cfg(windows)]
                    sole_worker_port: None,
                },
                true,
            ))
        })
        .unwrap();
        assert_eq!(observed.worker, Some(new));
        assert_eq!(samples.next(), None);
        assert!(
            await_replacement(Instant::now() + Duration::from_millis(20), &old, || {
                Err(inventory::UnclassifiedNilConnection.into())
            })
            .is_err()
        );
    }

    #[test]
    fn protected_foreign_census_is_opaque_and_cannot_own_listener_or_descendant() {
        let full = |pid, parent, name: &str| CensusIdentity {
            pid,
            parent,
            birth_filetime: 100,
            executable: std::env::temp_dir().join(name),
            command: format!("{name} original"),
        };
        let mut census = ShutdownCensus {
            observer: CensusObserverRow {
                identity: full(20, 1, "pwsh.exe"),
            },
            owned: vec![
                full(10, 1, "ragent.exe"),
                full(11, 1, "ras.exe"),
                full(12, 10, "conhost.exe"),
            ],
            foreign: vec![ForeignProcessFact {
                pid: 900,
                parent: 800,
                birth_filetime: None,
                executable_present: false,
                executable_path_sha256: None,
                command_present: false,
                command_sha256: None,
                private_root_marker: None,
            }],
            listeners: vec![Listener {
                pid: 10,
                port: 7540,
            }],
        };
        let seeds = BTreeSet::from([10, 11]);
        assert!(require_shutdown_census(&census, &seeds).is_ok());
        census.listeners.push(Listener {
            pid: 900,
            port: 7545,
        });
        let foreign = require_shutdown_census(&census, &seeds).unwrap_err();
        assert_eq!(missing_shutdown_listener_pid(&foreign), None);
        census.listeners.last_mut().unwrap().pid = 901;
        let missing = require_shutdown_census(&census, &seeds).unwrap_err();
        assert_eq!(missing_shutdown_listener_pid(&missing), Some(901));
        census.listeners.pop();
        census.foreign[0].parent = 12;
        assert!(require_shutdown_census(&census, &seeds).is_err());
        for parent in [10, 12] {
            census.foreign[0].parent = parent;
            census.foreign[0].birth_filetime = Some(90);
            assert!(require_shutdown_census(&census, &seeds).is_ok());
            census.foreign[0].birth_filetime = Some(91);
            assert!(require_shutdown_census(&census, &seeds).is_err());
        }
        let mut old_root_process = full(901, 10, "older-root-marker.exe");
        old_root_process.birth_filetime = 90;
        census.owned.push(old_root_process);
        assert!(require_shutdown_census(&census, &seeds).is_err());
        census.owned.pop();
        census.foreign[0].birth_filetime = None;
        census.foreign[0].parent = 800;
        census.foreign[0].private_root_marker = Some(true);
        assert!(require_shutdown_census(&census, &seeds).is_err());
        census.foreign[0].private_root_marker = None;
        census.owned.push(full(901, 800, "unknown-root-marker.exe"));
        assert!(require_shutdown_census(&census, &seeds).is_err());
        census.owned.pop();
        census.owned[2].command.clear();
        assert!(require_shutdown_census(&census, &seeds).is_err());
        let script = shutdown_census_script("C:\\owned", "10,11", "7540,7545", false, false);
        assert!(script.contains("if($selected)"));
        assert!(script.contains("command_sha256="));
        assert!(!script.contains("Name -in"));
        let native_tcp = shutdown_census_script("C:\\owned", "10,11", "7540,7545", true, false);
        assert!(native_tcp.contains("$listeners=@()"));
        assert!(!native_tcp.contains("Get-NetTCPConnection"));
        assert!(native_tcp.contains("CreationDate,ExecutablePath,CommandLine"));
        assert!(native_tcp.contains("command_sha256="));
        assert!(!script.contains("__ROOT__"));
    }

    #[test]
    fn shutdown_graph_requires_every_complete_original_and_pinned_descendant() {
        let platform = std::env::temp_dir().join("owned-shutdown-platform");
        let console = std::env::temp_dir().join("trusted-os/System32/conhost.exe");
        let make = |pid, parent, name: &str| CensusIdentity {
            pid,
            parent,
            birth_filetime: 100,
            executable: platform.join(name),
            command: format!("{name} exact original command"),
        };
        let agent = make(10, 1, "ragent.exe");
        let ras = make(11, 1, "ras.exe");
        let worker = make(12, 10, "rphost.exe");
        let identity = |row: &CensusIdentity| ProcessIdentity {
            pid: row.pid,
            parent: row.parent,
            birth_100ns: 106,
            executable: row.executable.clone(),
            command_sha256: format!("{:X}", Sha256::digest(row.command.as_bytes())),
        };
        let binding = LifetimeBinding {
            nonce: Uuid::new_v4(),
            root: std::env::temp_dir(),
            cluster: Uuid::new_v4(),
            infobase: Uuid::new_v4(),
            database: "one".into(),
            agent: identity(&agent),
            ras: identity(&ras),
        };
        let clean = [&agent, &ras, &worker];
        assert!(require_shutdown_graph(&clean, &clean, &platform, &console, &binding).is_ok());
        let console_row = CensusIdentity {
            pid: 13,
            parent: 10,
            birth_filetime: 100,
            executable: console.clone(),
            command: "exact inherited lifecycle console".into(),
        };
        let with_console = [&agent, &ras, &worker, &console_row];
        assert!(
            require_shutdown_graph(&with_console, &with_console, &platform, &console, &binding)
                .is_ok()
        );
        let foreign_console = CensusIdentity {
            executable: platform.join("conhost.exe"),
            ..console_row
        };
        let foreign = [&agent, &ras, &worker, &foreign_console];
        assert!(require_shutdown_graph(&foreign, &foreign, &platform, &console, &binding).is_err());
        assert!(require_working_image(&foreign_console, &platform.join("rphost.exe"), 99).is_err());
        let make_observation = || Observation {
            binding: binding.clone(),
            registrations: BTreeSet::from([binding.infobase]),
            loaded: BTreeSet::from([binding.infobase]),
            worker: Some((Uuid::new_v4(), identity(&worker))),
            password_only_admins_exact: true,
            authenticated_inventory_exact: true,
            lease_original_handle_exact: true,
            unknown_administration: false,
        };
        let retained = BTreeSet::from([binding.infobase]);
        assert!(require_sole_target_inventory(&make_observation(), &binding, &retained).is_ok());
        for drift in [
            "second_registration",
            "second_load",
            "unregistered",
            "admin",
            "lease",
            "uuid",
        ] {
            let mut o = make_observation();
            match drift {
                "second_registration" => {
                    o.registrations.insert(Uuid::new_v4());
                }
                "second_load" => {
                    o.loaded.insert(Uuid::new_v4());
                }
                "unregistered" => o.registrations.clear(),
                "admin" => o.unknown_administration = true,
                "lease" => o.lease_original_handle_exact = false,
                _ => o.binding.infobase = Uuid::new_v4(),
            }
            assert!(
                require_sole_target_inventory(&o, &binding, &retained).is_err(),
                "{drift}"
            );
        }
        assert!(
            require_sole_target_inventory(
                &make_observation(),
                &binding,
                &BTreeSet::from([binding.infobase, Uuid::new_v4()])
            )
            .is_err()
        );
        for change in [
            "parent",
            "birth",
            "command",
            "foreign_image",
            "unknown_image",
        ] {
            let mut changed = make(12, 10, "rphost.exe");
            match change {
                "parent" => changed.parent = 99,
                "birth" => changed.birth_filetime += 1,
                "command" => changed.command.push('x'),
                "foreign_image" => {
                    changed.executable = std::env::temp_dir().join("foreign/rphost.exe")
                }
                _ => changed.executable = platform.join("powershell.exe"),
            }
            let altered = [&agent, &ras, &changed];
            assert!(
                require_shutdown_graph(&clean, &altered, &platform, &console, &binding).is_err(),
                "{change}"
            );
            if change.ends_with("image") {
                assert!(
                    require_shutdown_graph(&altered, &altered, &platform, &console, &binding)
                        .is_err()
                );
            }
        }
        assert!(
            require_shutdown_graph(&clean, &[&agent, &ras], &platform, &console, &binding).is_err()
        );
        let mut overlap = binding.clone();
        overlap.agent.birth_100ns = 109;
        assert!(require_shutdown_graph(&clean, &clean, &platform, &console, &overlap).is_ok());
        overlap.agent.birth_100ns = 110;
        assert!(require_shutdown_graph(&clean, &clean, &platform, &console, &overlap).is_err());
        overlap = binding;
        overlap.ras.command_sha256 = "0".repeat(64);
        assert!(require_shutdown_graph(&clean, &clean, &platform, &console, &overlap).is_err());
    }

    #[test]
    fn working_image_without_any_listener_still_requires_exact_pinned_executable() {
        let expected = std::env::temp_dir()
            .join("owned-platform")
            .join("rphost.exe");
        let mut row = CensusIdentity {
            pid: 44,
            parent: 40,
            birth_filetime: 101,
            executable: expected.clone(),
            command: "working command".into(),
        };
        assert!(require_working_image(&row, &expected, 100).is_ok());
        row.executable = std::env::temp_dir()
            .join("foreign-platform")
            .join("rphost.exe");
        assert!(require_working_image(&row, &expected, 100).is_err());
        row.executable = expected;
        assert!(require_working_image(&row, &row.executable, 101).is_err());
        assert!(require_working_image(&row, &PathBuf::from("rphost.exe"), 100).is_err());
    }

    #[test]
    fn retire_does_not_dispatch_after_preflight_exhausts_its_budget() {
        let mut calls = Vec::new();
        let budget = Duration::from_millis(40);
        let now = std::cell::Cell::new(Instant::now());
        let deadline = now.get() + budget;
        let result = retire_after_preflight(
            &mut calls,
            deadline,
            || now.get(),
            |calls| {
                calls.push("attest");
                now.set(deadline);
                Ok(())
            },
            |calls| {
                calls.push("dispatch");
                Ok(())
            },
        );
        assert_eq!(calls, ["attest"]);
        assert!(result.unwrap_err().to_string().contains("no signal sent"));
    }

    #[test]
    fn operation_phases_never_extend_external_deadline() {
        let now = Instant::now();
        let short = Duration::from_secs(60);
        let long = Duration::from_secs(240);
        let outer = now + short;
        assert_eq!(phase_deadline(None, now, short).unwrap(), outer);
        assert_eq!(phase_deadline(Some(outer), now, long).unwrap(), outer);
        assert_eq!(phase_deadline(Some(now + long), now, short).unwrap(), outer);
        assert!(phase_deadline(Some(now), now, long).is_err());
    }

    #[test]
    fn startup_deadline_never_admits_a_late_success_or_next_command() {
        let deadline = Instant::now();
        assert!(
            remaining_budget(
                Some(deadline),
                deadline - Duration::from_nanos(1),
                Duration::from_secs(120)
            )
            .is_ok()
        );
        assert!(remaining_budget(Some(deadline), deadline, Duration::from_secs(120)).is_err());
        assert!(
            remaining_budget(
                Some(deadline),
                deadline + Duration::from_nanos(1),
                Duration::from_secs(120)
            )
            .is_err()
        );
        assert_eq!(
            remaining_budget(None, deadline, Duration::from_secs(5)).unwrap(),
            Duration::from_secs(5)
        );
    }

    #[test]
    fn every_endpoint_listener_needs_both_complete_owned_censuses() {
        let platform = std::env::temp_dir().join("native-platform");
        let root = std::env::temp_dir().join("managed-fresh-nonce");
        let make = |pid, name: &str| CensusIdentity {
            pid,
            parent: 1,
            birth_filetime: 100,
            executable: platform.join(name),
            command: format!("{name} private"),
        };
        let agent = make(2, "ragent.exe");
        let ras = make(3, "ras.exe");
        let worker = make(4, "rphost.exe");
        let first = vec![&agent, &ras, &worker];
        let listeners = vec![
            Listener { port: 2540, pid: 2 },
            Listener { port: 2545, pid: 3 },
            Listener { port: 2560, pid: 4 },
        ];
        let check = |ls: &[Listener], second: &[&CensusIdentity], ca: &[CensusIdentity]| {
            listener_authority(
                ls,
                &first,
                second,
                &platform,
                &root,
                ca,
                &[],
                (2540, 2),
                (2545, 3),
            )
        };
        assert!(check(&listeners, &first, &[]).unwrap());
        assert!(!check(&[], &first, &[]).unwrap()); // Read-only startup can wait; cannot issue RAC.
        assert!(check(&listeners, &[&agent, &ras], &[]).is_err()); // exited/missing listener
        let mut changed = make(4, "rphost.exe");
        changed.birth_filetime += 1;
        assert!(check(&listeners, &[&agent, &ras, &changed], &[]).is_err());
        for ls in [
            vec![Listener { port: 2540, pid: 4 }],
            vec![Listener {
                port: 2545,
                pid: 99,
            }],
        ] {
            assert!(check(&ls, &first, &[]).is_err());
        }
        let foreign = CensusIdentity {
            pid: 99,
            parent: 1,
            birth_filetime: 200,
            executable: platform.join("ragent.exe"),
            command: root.to_string_lossy().into_owned(),
        };
        assert!(check(&listeners, &first, std::slice::from_ref(&foreign)).is_err());

        let mut auxiliary = make(5, "dbda.exe");
        auxiliary.parent = agent.pid;
        auxiliary.command = root.to_string_lossy().into_owned();
        let second = [&agent, &ras, &worker, &auxiliary];
        let check_second = |owned: &[&CensusIdentity]| {
            listener_authority(
                &listeners,
                &first,
                owned,
                &platform,
                &root,
                &[],
                std::slice::from_ref(&auxiliary),
                (2540, 2),
                (2545, 3),
            )
        };
        assert!(check_second(&second).unwrap());
        assert!(check_second(&first).is_err());
        let alien = make(4, "powershell.exe");
        assert!(
            listener_authority(
                &listeners,
                &[&agent, &ras, &alien],
                &[&agent, &ras, &alien],
                &platform,
                &root,
                &[],
                &[],
                (2540, 2),
                (2545, 3)
            )
            .is_err()
        );
    }

    #[test]
    fn census_public_diagnostic_requires_exact_generated_protocol() {
        let report = |exit, out: &[u8], err: &[u8]| {
            creator_diagnostic(
                &census_collector_text((exit, out.to_vec(), err.to_vec())).unwrap_err(),
            )
        };
        let row = b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE 684 3\r\n";
        assert_eq!(
            report(79, row, b""),
            "census selected process PID 684 incomplete (missing executable=true, command=true, birth=false)"
        );
        assert_eq!(
            report(79, b"IBCMD_CENSUS_V1 CIM_QUERY -2146233088 1\n", b""),
            "census Win32_Process CIM query failed (HRESULT 0x80131500, CIM status 1)"
        );
        for (exit, out, err) in [
            (1, row.as_slice(), b"".as_slice()),
            (79, row.as_slice(), b"secret stderr".as_slice()),
            (79, b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE 684 8\n", b""),
            (79, b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE 684 3\nextra", b""),
        ] {
            assert_eq!(
                report(exit, out, err),
                "managed utility command failed; arguments/output redacted"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn incomplete_live_cim_projection_requires_original_helper_exit() {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

        let system = Path::new(r"C:\Windows\System32");
        let image = system.join("cmd.exe");
        let job = quarantine::BootstrapJob::new().unwrap();
        let tracker = listeners::HelperTracker::start(&job, &image).unwrap();
        let mut helper = Command::new(&image)
            .args(["/d", "/q", "/k"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        job.assign(&helper).unwrap();
        let snapshot = listeners::HelperSnapshot::capture(&job, &image).unwrap();
        let unrelated = quarantine::BootstrapJob::new().unwrap();
        let foreign = listeners::HelperSnapshot::capture(&unrelated, &image).unwrap();
        let pid = helper.id();
        // Keep the actual WMI row's PID and creation time. Inject only the
        // missing image/command fields at the projection boundary.
        let script = shutdown_census_script("ibcmd-isolated-cim-fault", &pid.to_string(), "0", true, false)
            .replace(
                "if(!$p.CreationDate){$missing=$missing -bor 4}",
                &format!("if($p.ProcessId -eq {pid}){{$missing=3}}; if(!$p.CreationDate){{$missing=$missing -bor 4}}"),
            );
        let output = Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        let error =
            census_collector_text((output.status.code().unwrap(), output.stdout, output.stderr))
                .unwrap_err();
        let (reported_pid, birth) =
            incomplete_selected_birth(&error).expect("exact incomplete CIM receipt");
        assert_eq!(reported_pid, pid);
        assert_eq!(
            listeners::job_pid_diagnostic(pid, birth, &job),
            listeners::JobPidState::LiveOriginal
        );
        assert_eq!(
            listeners::job_pid_diagnostic(pid, birth, &unrelated),
            listeners::JobPidState::LiveOutside
        );
        assert_eq!(
            listeners::job_pid_diagnostic(pid, birth - 100, &job),
            listeners::JobPidState::BirthMismatch
        );
        assert_eq!(
            listeners::recover_startup_helper_image(pid, birth, &job, &image).unwrap(),
            image
        );
        assert!(listeners::recover_startup_helper_image(pid, birth, &unrelated, &image).is_err());
        assert!(listeners::recover_startup_helper_image(pid, birth - 100, &job, &image).is_err());
        let auxiliary = CensusIdentity {
            pid,
            parent: std::process::id(),
            birth_filetime: birth,
            executable: image.clone(),
            command: "local test".into(),
        };
        assert!(snapshot.is_original_helper(&auxiliary));
        assert!(!foreign.is_original_helper(&auxiliary));
        let mut other_birth = auxiliary.clone();
        other_birth.birth_filetime -= 100;
        assert!(!snapshot.is_original_helper(&other_birth));
        assert!(
            !snapshot.proved_exit(pid, birth).unwrap(),
            "live opaque row must refuse"
        );
        helper.kill().unwrap();
        helper.wait().unwrap();
        assert_eq!(
            listeners::job_pid_diagnostic(pid, birth, &job),
            listeners::JobPidState::ExitedOriginal
        );
        assert!(listeners::recover_startup_helper_image(pid, birth, &job, &image).is_err());
        let interval = tracker.finish().unwrap();
        assert!(
            interval.proved_exit(pid, birth).unwrap(),
            "proved helper born after interval start"
        );
        assert!(
            !foreign.proved_exit(pid, birth).unwrap(),
            "otherwise matching process outside the original Job must refuse"
        );
        assert!(
            !snapshot.proved_exit(pid, birth - 100).unwrap(),
            "wrong birth must refuse"
        );
        assert!(
            snapshot.proved_exit(pid, birth).unwrap(),
            "exact exited helper allows only resampling"
        );
    }

    #[test]
    fn incomplete_cim_reports_only_typed_provenance_fields() {
        let good =
            b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE_BIRTH 98184 3 133000000000000000 102548 5 2\n";
        let error = census_refusal_token(good).expect("canonical receipt");
        assert!(is_incomplete_shutdown_helper(&error));
        #[cfg(windows)]
        {
            let root_marked = census_refusal_token(
                b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE_BIRTH 98184 1 133000000000000000 102548 5 6\n",
            )
            .expect("canonical receipt");
            assert_eq!(
                root_marked_shutdown_helper(&root_marked),
                Some((98184, 133000000000000000))
            );
            assert!(!is_incomplete_shutdown_helper(&root_marked));
            assert_eq!(root_marked_shutdown_helper(&error), None);
        }
        for unrelated in [
            b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE_BIRTH 98184 3 133000000000000000 102548 6 2\n",
            b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE_BIRTH 98184 3 133000000000000000 102548 5 8\n",
        ] {
            let refusal = census_refusal_token(unrelated).expect("canonical refusal");
            assert!(!is_incomplete_shutdown_helper(&refusal));
        }
        assert_eq!(
            error.to_string(),
            "census selected process PID 98184 incomplete (missing executable=true, command=true, birth=false); parent=102548 CIM image=dbda birth FILETIME=133000000000000000 selection=PPID graph kernel=not sampled"
        );
        for malformed in [
            b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE_BIRTH 98184 3 133000000000000000 102548 hostile.exe 2\n".as_slice(),
            b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE_BIRTH 98184 3 133000000000000000 102548 5 0\n",
            b"IBCMD_CENSUS_V1 OWNED_INCOMPLETE_BIRTH 98184 3 133000000000000000 0102548 5 2\n",
        ] {
            assert!(census_refusal_token(malformed).is_none());
        }
    }

    #[test]
    fn public_creator_diagnostic_omits_command_output() {
        assert_eq!(
            creator_diagnostic(&anyhow::anyhow!("endpoint owner mismatch")),
            "endpoint owner mismatch"
        );
        let native_error =
            anyhow::Error::msg(String::from("registration password in native output"));
        assert_eq!(creator_diagnostic(&native_error), "native creation failed");
        let error = native_error.context(listener_failure(
            &Listener {
                pid: 73,
                port: 19544,
            },
            "second CIM",
            "unproved birth",
        ));
        assert_eq!(
            creator_diagnostic(&error),
            "protected listener PID 73 port 19544 during second CIM: unproved birth"
        );
    }

    #[test]
    fn retained_diagnostic_extracts_typed_listener_without_its_secret_source() {
        let underlying = anyhow::Error::msg(String::from("SQL password=not-for-output"));
        let error = underlying
            .context(listener_failure(
                &Listener {
                    pid: 73,
                    port: 19544,
                },
                "second CIM",
                "unproved birth",
            ))
            .context("registration wrapper");
        assert_eq!(
            retained_diagnostic(&error).as_deref(),
            Some("protected listener PID 73 port 19544 during second CIM: unproved birth")
        );
    }

    #[test]
    fn retained_load_reasons_distinguish_boundaries_without_exposing_sources() {
        for (boundary, expected) in [
            (
                "managed infobase authenticated physical readback",
                "infobase physical target readback",
            ),
            (
                "managed load post-authentication census",
                "load post-authentication census",
            ),
            (
                "managed load post-authentication target inventory",
                "load post-authentication target inventory",
            ),
            ("managed load thin-client image", "load thin-client image"),
            (
                "managed load thin-client admission",
                "load thin-client admission",
            ),
        ] {
            let error =
                anyhow::Error::msg(String::from("private SQL credential")).context(boundary);
            assert_eq!(
                retained_diagnostic(&error),
                Some(format!("{expected} unproved"))
            );
        }
        let unknown = anyhow::Error::msg(String::from("untrusted infobase load message"));
        assert!(retained_diagnostic(&unknown).is_none());
    }

    #[test]
    fn native_denials_require_the_measured_family_credentials_and_response() {
        let wrong = "FF4DEF87D95357DEB3C3932A6754976DE8ABDEADDB8324ED7F54D76AA1401705";
        let agent_os = "CE06CEF451324DD69E2563A5A1E87CC13B5ADBE8DA5406E730FDBE45736E309B";
        for (family, kind, expected) in [
            (AdminFamily::Agent, AdminCredentials::WrongPassword, wrong),
            (AdminFamily::Agent, AdminCredentials::ImplicitOs, agent_os),
            (AdminFamily::Cluster, AdminCredentials::WrongPassword, wrong),
            (AdminFamily::Cluster, AdminCredentials::ImplicitOs, wrong),
        ] {
            let receipt = |exit, stdout: &[u8], stderr: &str| DenialFingerprint {
                family,
                kind,
                exit,
                stdout: format!("{:X}", Sha256::digest(stdout)),
                stderr: stderr.into(),
            };
            assert!(measured_denial_2342(&receipt(-1, b"", expected)));
            assert!(!measured_denial_2342(&receipt(0, b"", expected)));
            assert!(!measured_denial_2342(&receipt(-1, b"unexpected", expected)));
            assert!(!measured_denial_2342(&receipt(-1, b"", "")));
            assert!(!measured_denial_2342(&DenialFingerprint {
                kind: AdminCredentials::Correct,
                ..receipt(-1, b"", expected)
            }));
        }
    }

    #[test]
    fn unknown_and_duplicate_inventory_lines_refuse_instead_of_losing_history() {
        assert!(blocks("infobase: a\ninfobase: b").is_err());
        assert!(blocks("unexpected output").is_err());
        assert!(blocks(&"a: b\n\n".repeat(129)).is_err());
        assert!(blocks("").unwrap().is_empty());
    }
}
