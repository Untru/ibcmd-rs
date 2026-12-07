use super::*;
use serde::Serialize;

const LOG_LIMIT: u64 = 256 * 1024;
const READY: &str = "observer-ready.json";
const COMPLETE: &str = "observer-complete.json";
const FAILED_POLL: &[u8] = b" ERR ";
const NEW_GENERATION: &[u8] = b" OK sentinel=2";
const HANDOFF_POLL: &[u8] = b" HANDOFF";

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
struct Client {
    pid: u32,
    birth: u64,
    bound_log: bool,
}

struct Receipt {
    session: Uuid,
    client: Client,
    worker: Uuid,
    worker_pid: u32,
    calls: u64,
    polls: usize,
}

pub(super) struct ThinObserver {
    log: PathBuf,
    previous_log: Vec<u8>,
    retained_log: Option<fs::File>,
    before: Option<Receipt>,
}

impl ThinObserver {
    pub(super) fn record(&self, journal: &mut Journal, event: &'static str) -> Result<()> {
        let proof = self.before.as_ref().context("observer receipt missing")?;
        journal.append(
            event,
            serde_json::json!({
                "session": proof.session.to_string(),
                "client": &proof.client,
                "worker": proof.worker.to_string(),
                "worker_pid": proof.worker_pid,
                "calls": proof.calls,
                "polls": proof.polls,
            }),
        )
    }
}

impl ManagedWorker<NativeRuntime> {
    /// Enable the observer after load. The ready file locates a fresh poll log;
    /// neither file substitutes for the owner's authenticated inventory.
    #[doc(hidden)]
    pub fn enable_thin_client_observation(&mut self) -> Result<()> {
        self.prepare()?;
        self.journal.require_original()?;
        let root = &self.binding.root;
        // The client is external to the managed process graph. Its command
        // line must not name the live registry/root (the census rejects that
        // for every foreign process).
        let log = self
            .runtime
            .options
            .parent
            .join(format!("observer-{}.log", self.binding.nonce));
        if self.runtime.thin_observer.is_some()
            || !log
                .symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            bail!("managed thin observer requires a fresh poll path");
        }
        let bytes = serde_json::to_vec(&serde_json::json!({
            "nonce": self.binding.nonce.to_string(),
            "cli_pid": std::process::id(),
            "target": self.binding.database,
            "cluster": self.binding.cluster.to_string(),
            "infobase": self.binding.infobase.to_string(),
            "poll_path": &log,
        }))?;
        create_signal(&root.join(READY), &bytes)?;
        self.runtime.thin_observer = Some(ThinObserver {
            log,
            previous_log: Vec::new(),
            retained_log: None,
            before: None,
        });
        Ok(())
    }

    /// The caller builds and checks the SQL plan after this opt-in wait.
    #[doc(hidden)]
    pub fn observe_thin_client_before_plan(&mut self) -> Result<()> {
        if self.runtime.thin_observer.is_none() {
            return Ok(());
        }
        self.prepare()?;
        let worker = self
            .admitted_worker
            .clone()
            .context("observer worker missing")?;
        self.journal.require_original()?;
        self.runtime
            .observe_thin_client(&worker, false, &mut self.journal)?;
        self.prepare()?;
        if self.admitted_worker.as_ref() != Some(&worker) {
            bail!("managed observer worker changed during prepublication wait");
        }
        Ok(())
    }
}

impl NativeRuntime {
    fn thin_rac_session(
        &mut self,
        worker: Uuid,
        retiring_worker: Option<Uuid>,
    ) -> Result<Option<(Uuid, u64)>> {
        let scoped = |object: &str| {
            vec![
                object.into(),
                "list".into(),
                format!("--cluster={}", self.binding.cluster),
            ]
        };
        let sessions_query = scoped("session");
        let connections_query = scoped("connection");
        let sessions = blocks(&self.rac(sessions_query.clone(), false, true)?)?;
        let connections = blocks(&self.rac(connections_query, false, true)?)?;
        let confirmed = blocks(&self.rac(sessions_query, false, true)?)?;
        let read = |sessions: &[BTreeMap<String, String>]| {
            thin_session(
                sessions,
                &connections,
                self.binding.infobase,
                worker,
                retiring_worker,
                &self.options.infobase_user,
            )
        };
        let (Some((before, calls_before)), Some((after, calls_after))) =
            (read(&sessions)?, read(&confirmed)?)
        else {
            return Ok(None);
        };
        if before != after || calls_after < calls_before {
            bail!("managed thin session changed during connection read");
        }
        Ok(Some((after, calls_after)))
    }

    pub(super) fn recheck_thin_client(&mut self, worker: &WorkingProcess) -> Result<()> {
        let Some(observer) = &self.thin_observer else {
            return Ok(());
        };
        let before = observer
            .before
            .as_ref()
            .context("observer did not prove the initial session")?;
        let (expected_session, expected_calls, expected_client) =
            (before.session, before.calls, before.client.clone());
        let path = observer.log.clone();
        let (session, calls) = self
            .thin_rac_session(worker.0, None)?
            .context("original thin RAC session missing before commit")?;
        let client = self
            .thin_client_socket(worker.1.pid, &path)?
            .context("original thin client socket missing before commit")?;
        if client != expected_client || session != expected_session || calls < expected_calls {
            bail!("original live client/session changed before commit");
        }
        self.thin_observer
            .as_mut()
            .context("observer was lost before commit")?
            .verify_retained_log()?;
        Ok(())
    }

    pub(super) fn observe_thin_client(
        &mut self,
        worker: &WorkingProcess,
        after: bool,
        journal: &mut Journal,
    ) -> Result<()> {
        if self.thin_observer.is_none() {
            return Ok(());
        }
        let mut observer = self.thin_observer.take().context("observer missing")?;
        let limit = self.handoff_observation_budget();
        let result = (|| {
            self.operation_phase(limit, |runtime| {
                let deadline = runtime
                    .operation_phase_deadline
                    .context("thin observer deadline missing")?;
                runtime.wait_for_thin_client(worker, &mut observer, after, deadline)
            })?;
            if after {
                self.operation_phase(limit, |runtime| {
                    let deadline = runtime
                        .operation_phase_deadline
                        .context("thin observer exit deadline missing")?;
                    runtime.wait_for_observer_exit(&observer, deadline)?;
                    observer.verify_retained_log()?;
                    super::super::child::require_deadline(deadline)
                })?;
                observer.record(journal, "observer_after_handoff")?;
                journal.append("observer_exit_confirmed", ())?;
            } else {
                observer.record(journal, "observer_before_publication")?;
            }
            Ok(())
        })();
        self.thin_observer = Some(observer);
        result
    }

    fn wait_for_observer_exit(&mut self, observer: &ThinObserver, deadline: Instant) -> Result<()> {
        let receipt = observer.before.as_ref().context("observer result absent")?;
        let client = &receipt.client;
        let bytes = serde_json::to_vec(&serde_json::json!({
            "nonce": self.binding.nonce.to_string(),
            "cli_pid": std::process::id(),
            "client_pid": client.pid,
        }))?;
        super::super::child::require_deadline(deadline)?;
        create_signal(&self.binding.root.join(COMPLETE), &bytes)?;
        loop {
            let raw = self.shell(format!(
                "$ErrorActionPreference='Stop'; $p=Get-CimInstance Win32_Process -Filter 'ProcessId={}'; if(!$p){{'true'}}elseif([uint64]$p.CreationDate.ToFileTimeUtc() -eq {}){{'false'}}else{{throw 'managed observer PID drift'}}",
                client.pid, client.birth
            ))?;
            if serde_json::from_str::<bool>(&raw).context("managed thin client exit audit shape")? {
                let query = vec![
                    "session".into(),
                    "list".into(),
                    format!("--cluster={}", self.binding.cluster),
                ];
                let sessions = blocks(&self.rac(query, false, true)?)?;
                let observed = receipt.session.to_string();
                if !sessions
                    .iter()
                    .any(|row| row.get("session") == Some(&observed))
                {
                    return Ok(());
                }
            }
            sleep_until(deadline)?;
        }
    }

    fn wait_for_thin_client(
        &mut self,
        worker: &WorkingProcess,
        observer: &mut ThinObserver,
        after: bool,
        deadline: Instant,
    ) -> Result<()> {
        if after != observer.before.is_some() {
            bail!("managed thin observer phase mismatch");
        }
        let floor = if after {
            let floor = observer.read_current_log()?;
            // The client labels polls when it samples them. A buffered poll
            // taken before this signal keeps its original phase on retry.
            let mut phase = observer.log.clone().into_os_string();
            phase.push(".handoff");
            super::super::child::require_deadline(deadline)?;
            create_signal(Path::new(&phase), b"handoff\n")?;
            floor
        } else {
            Vec::new()
        };
        if !floor.starts_with(&observer.previous_log) {
            bail!("managed thin poll history changed");
        }
        let needed = if after { 3 } else { 1 };
        let retiring_worker = observer.before.as_ref().map(|before| before.worker);
        loop {
            let Some(bytes) = observer.read_log()? else {
                sleep_until(deadline)?;
                continue;
            };
            require_retained_generation(&bytes)?;
            let count = verified_polls(&floor, &bytes, b'1', after)?;
            if count >= needed
                && let Some((session, calls)) = self.thin_rac_session(worker.0, retiring_worker)?
                && let Some(client) = self.thin_client_socket(worker.1.pid, &observer.log)?
            {
                if Instant::now() >= deadline {
                    bail!("managed thin observer deadline exceeded");
                }
                if let Some(before) = &observer.before
                    && (before.client != client
                        || before.session != session
                        || before.calls >= calls)
                {
                    bail!("original live client/session or server-call continuity unproved");
                }
                observer.before = Some(Receipt {
                    session,
                    client,
                    worker: worker.0,
                    worker_pid: worker.1.pid,
                    calls,
                    polls: count,
                });
                observer.previous_log = bytes;
                return Ok(());
            }
            sleep_until(deadline)?;
        }
    }

    #[cfg(windows)]
    fn thin_client_socket(&mut self, worker: u32, poll_log: &Path) -> Result<Option<Client>> {
        let pinned = self
            .protected
            .as_ref()
            .and_then(|p| p.thin_client.as_ref())
            .context("observer requires pinned protected client")?;
        pinned.check()?;
        let image = pinned
            .path
            .to_str()
            .context("observer client path is not Unicode")?
            .replace('\'', "''");
        let log = poll_log
            .to_str()
            .context("observer poll path is not Unicode")?
            .replace('\'', "''");
        let raw = self.shell(format!(r#"
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
# The 2342 registry can advertise a scoped local IPv6 interface address.
$local=@(Get-NetIPAddress -AddressState Preferred | Select-Object -First 257 -ExpandProperty IPAddress)
if($local.Count -gt 256){{throw 'managed observer local address census bound'}}
$local+=@('127.0.0.1','::1')
$s=@(Get-NetTCPConnection -State Established | Where-Object {{ $_.LocalAddress -eq $_.RemoteAddress -and $_.LocalAddress -in $local }} | Select-Object -First 4097)
if($s.Count -gt 4096){{throw 'managed observer socket census bound'}}
$worker=@($s | Where-Object {{ $_.OwningProcess -eq {worker} -and $_.LocalPort -ge {} -and $_.LocalPort -le {} }})
$owner=@($s | Where-Object {{
  $r=$_
  @($worker | Where-Object {{ $_.RemotePort -eq $r.LocalPort -and $_.LocalPort -eq $r.RemotePort -and $_.LocalAddress -eq $r.RemoteAddress -and $_.RemoteAddress -eq $r.LocalAddress }}).Count -gt 0
}} | Select-Object -ExpandProperty OwningProcess -Unique)
$out=@(foreach($id in $owner) {{
  $p=Get-CimInstance Win32_Process -Filter ('ProcessId='+[uint32]$id)
  $arg=[regex]::Escape('/C'+'{log}')
  if($p.ExecutablePath -ieq '{image}') {{
    @{{pid=[uint32]$id;birth=[uint64]$p.CreationDate.ToFileTimeUtc();bound_log=($p.CommandLine -match ('(?:^|\s)(?:"'+$arg+'"|'+$arg+')(?=\s|$)'))}}
  }}
}})
ConvertTo-Json -InputObject $out -Compress
"#, self.options.worker_first, self.options.worker_last))?;
        let clients: Vec<Client> =
            serde_json::from_str(&raw).context("managed client TCP audit shape")?;
        match clients.as_slice() {
            [] => Ok(None),
            [client] if client.pid > 0 && client.birth > 0 && client.bound_log => {
                Ok(Some(client.clone()))
            }
            _ => bail!("managed client TCP audit ambiguous"),
        }
    }

    #[cfg(not(windows))]
    fn thin_client_socket(&mut self, _: u32, _: &Path) -> Result<Option<Client>> {
        bail!("managed client TCP audit requires Windows")
    }
}

fn create_signal(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn sleep_until(deadline: Instant) -> Result<()> {
    let remaining = deadline
        .checked_duration_since(Instant::now())
        .context("managed thin observer deadline exceeded")?;
    std::thread::sleep(remaining.min(Duration::from_millis(250)));
    Ok(())
}

impl ThinObserver {
    fn verify_retained_log(&mut self) -> Result<()> {
        let log = self.read_current_log()?;
        if !log.starts_with(&self.previous_log) {
            bail!("managed thin poll history changed");
        }
        require_retained_generation(&log)
    }

    fn read_log(&mut self) -> Result<Option<Vec<u8>>> {
        if self.retained_log.is_none() {
            self.retained_log = open_log(&self.log, true)?;
        }
        let Some(original) = &self.retained_log else {
            return Ok(None);
        };
        let Some(reader) = open_log(&self.log, false)? else {
            return Ok(None);
        };
        if file_id(original)? != file_id(&reader)? {
            bail!("managed thin poll path no longer names original file");
        }
        let mut bytes = Vec::new();
        reader.take(LOG_LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LOG_LIMIT {
            bail!("managed thin poll file capacity invalid");
        }
        Ok(Some(bytes))
    }

    fn read_current_log(&mut self) -> Result<Vec<u8>> {
        // The writer retries a blocked append-open with the same record.
        // The reader can also briefly lose the race to an exclusive writer.
        for _ in 0..5 {
            if let Some(bytes) = self.read_log()? {
                return Ok(bytes);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        bail!("managed thin poll file temporarily unavailable")
    }
}

fn open_log(path: &Path, metadata_only: bool) -> Result<Option<fs::File>> {
    let name = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !name.is_file() || name.len() > LOG_LIMIT {
        bail!("managed thin poll file shape or capacity invalid");
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        options
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
        if metadata_only {
            // Access 0 keeps the original file ID pinned and does not
            // conflict with the fixture's exclusive DATA writer.
            options.access_mode(0);
        }
    }
    #[cfg(not(windows))]
    let _ = metadata_only;
    let file = match options.open(path) {
        Ok(file) => file,
        #[cfg(windows)]
        Err(error)
            if error.raw_os_error()
                == Some(windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION as i32) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    let _ = file_id(&file)?;
    Ok(Some(file))
}

#[cfg(windows)]
fn file_id(file: &fs::File) -> Result<(u32, u32, u32)> {
    use std::mem::MaybeUninit;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, GetFileInformationByHandle,
    };
    let mut information = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::zeroed();
    // SAFETY: the live file handle and initialized output storage remain valid.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), information.as_mut_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    // SAFETY: the successful call initialized the output.
    let information = unsafe { information.assume_init() };
    if information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        bail!("managed thin poll path reparse point");
    }
    Ok((
        information.dwVolumeSerialNumber,
        information.nFileIndexHigh,
        information.nFileIndexLow,
    ))
}

#[cfg(not(windows))]
fn file_id(file: &fs::File) -> Result<SystemTime> {
    Ok(file.metadata()?.created()?)
}

fn verified_polls(floor: &[u8], bytes: &[u8], target: u8, after: bool) -> Result<usize> {
    let delta = bytes
        .strip_prefix(floor)
        .context("managed thin poll history was replaced")?;
    let boundary = floor.last().is_none_or(|&byte| byte == b'\n');
    let mut steps = BTreeSet::new();
    for row in delta
        .split_inclusive(|&byte| byte == b'\n')
        .skip(usize::from(!boundary))
    {
        let Some(row) = row.strip_suffix(b"\n") else {
            break;
        };
        let row = row.strip_suffix(b"\r").unwrap_or(row);
        let row = row.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(row);
        let mut marker = *b" OK sentinel=0";
        *marker.last_mut().expect("nonempty marker") = target;
        if let Some(prefix) = row.strip_suffix(marker.as_slice()) {
            let timestamp = if after {
                prefix.strip_suffix(HANDOFF_POLL)
            } else {
                Some(prefix)
            };
            if let Some(timestamp) = timestamp.filter(|value| valid_poll_timestamp(value)) {
                steps.insert(timestamp);
            }
        }
    }
    Ok(steps.len())
}

fn require_retained_generation(bytes: &[u8]) -> Result<()> {
    for row in bytes.split_inclusive(|&byte| byte == b'\n') {
        let Some(row) = row.strip_suffix(b"\n") else {
            break;
        };
        let row = row.strip_suffix(b"\r").unwrap_or(row);
        let row = row.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(row);
        if row
            .windows(FAILED_POLL.len())
            .any(|part| part == FAILED_POLL)
            || row.strip_suffix(NEW_GENERATION).is_some_and(|prefix| {
                valid_poll_timestamp(prefix.strip_suffix(HANDOFF_POLL).unwrap_or(prefix))
            })
        {
            bail!("original thin client failed a poll or read a different generation");
        }
    }
    Ok(())
}

// The exact fixture runs with a Russian or ISO date and a one/two digit hour.
fn valid_poll_timestamp(timestamp: &[u8]) -> bool {
    let Some((date, time)) = timestamp.split_at_checked(10) else {
        return false;
    };
    let year_first = date.get(4) == Some(&b'-');
    let punctuation = if year_first {
        [(4, b'-'), (7, b'-')]
    } else {
        [(2, b'.'), (5, b'.')]
    };
    if !date.iter().enumerate().all(|(index, byte)| {
        punctuation
            .iter()
            .find(|(position, _)| *position == index)
            .map_or_else(|| byte.is_ascii_digit(), |(_, mark)| byte == mark)
    }) {
        return false;
    }
    let Some(time) = time.strip_prefix(b" ") else {
        return false;
    };
    let parts: Vec<_> = time.split(|&byte| byte == b':').collect();
    matches!(parts.as_slice(), [hour, min, sec]
        if (1..=2).contains(&hour.len()) && min.len() == 2 && sec.len() == 2
        && parts.iter().all(|part| part.iter().all(u8::is_ascii_digit)))
}

fn thin_session(
    sessions: &[BTreeMap<String, String>],
    connections: &[BTreeMap<String, String>],
    infobase: Uuid,
    worker: Uuid,
    retiring_worker: Option<Uuid>,
    user: &str,
) -> Result<Option<(Uuid, u64)>> {
    let thin = |row: &BTreeMap<String, String>, field: &str| {
        row.get(field)
            .is_some_and(|value| value.trim_matches('"') == "1CV8C")
    };
    let id = |row: &BTreeMap<String, String>, field: &str| -> Result<Uuid> {
        Ok(Uuid::parse_str(
            row.get(field).context("thin client UUID missing")?,
        )?)
    };
    let mut sessions = sessions.iter().filter(|row| thin(row, "app-id"));
    let Some(session) = sessions.next() else {
        return Ok(None);
    };
    if sessions.next().is_some()
        || id(session, "infobase")? != infobase
        || session
            .get("user-name")
            .is_none_or(|value| value.trim_matches('"') != user)
    {
        bail!("ambiguous or foreign managed thin session");
    }
    let session_id = id(session, "session")?;
    let process = id(session, "process")?;
    let is_retiring = |process| Some(process) == retiring_worker && process != worker;
    if session_id.is_nil() || (process != worker && !process.is_nil() && !is_retiring(process)) {
        bail!("managed thin session worker or UUID unproved");
    }
    let mut connected = false;
    let mut rebinding = is_retiring(process);
    for conn in connections.iter().filter(|row| thin(row, "application")) {
        let process = id(conn, "process")?;
        if id(conn, "infobase")? != infobase || id(conn, "connection")?.is_nil() {
            bail!("managed thin connection target or worker unproved");
        }
        if process == worker {
            connected = true;
        } else if is_retiring(process) {
            rebinding = true;
        } else {
            bail!("managed thin connection target or worker unproved");
        }
    }
    if !connected || rebinding {
        return Ok(None);
    }
    let calls = session
        .get("calls-all")
        .context("managed thin server call count missing")?
        .parse()?;
    Ok(Some((session_id, calls)))
}

#[cfg(test)]
#[path = "observer_tests.rs"]
mod tests;
