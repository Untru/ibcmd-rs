use std::mem::{offset_of, size_of};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, NO_ERROR,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

use super::Listener;

pub(super) fn selected(ports: &[u16]) -> Result<Vec<Listener>> {
    let mut listeners = Vec::new();
    for (family, header, stride, port_at, pid_at) in [
        (
            AF_INET,
            offset_of!(MIB_TCPTABLE_OWNER_PID, table),
            size_of::<MIB_TCPROW_OWNER_PID>(),
            offset_of!(MIB_TCPROW_OWNER_PID, dwLocalPort),
            offset_of!(MIB_TCPROW_OWNER_PID, dwOwningPid),
        ),
        (
            AF_INET6,
            offset_of!(MIB_TCP6TABLE_OWNER_PID, table),
            size_of::<MIB_TCP6ROW_OWNER_PID>(),
            offset_of!(MIB_TCP6ROW_OWNER_PID, dwLocalPort),
            offset_of!(MIB_TCP6ROW_OWNER_PID, dwOwningPid),
        ),
    ] {
        let table = owner_table(u32::from(family))?;
        let count = *table.first().context("missing listener count")? as usize;
        let rows = table.get(header / 4..).context("short listener table")?;
        let width = stride / 4;
        ensure!(count <= rows.len() / width, "truncated TCP listener census");
        for row in rows.chunks_exact(width).take(count) {
            let port = u16::from_be(row[port_at / 4] as u16);
            if ports.contains(&port) {
                ensure!(listeners.len() < 512, "managed listener bound exceeded");
                listeners.push(Listener {
                    port,
                    pid: row[pid_at / 4],
                });
            }
        }
    }
    Ok(listeners)
}

/// Readiness hint only. The caller still proves both full endpoint censuses
/// and retains the original worker handle before accepting its identity.
pub(super) fn has_job_image(
    ports: &[u16],
    job: &super::quarantine::BootstrapJob,
    image: &std::path::Path,
) -> Result<bool> {
    use std::collections::BTreeSet;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    let pids: BTreeSet<_> = selected(ports)?.into_iter().map(|row| row.pid).collect();
    let mut ready = false;
    for pid in pids {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            let error = std::io::Error::last_os_error();
            // The listener observation is already obsolete if its PID exited.
            if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                continue;
            }
            return Err(error).context("open private startup listener for query");
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
        ensure!(
            job.contains(handle.as_raw_handle())?,
            "startup listener outside original Job"
        );
        let mut path = vec![0u16; 32768];
        let mut length = path.len() as u32;
        if unsafe {
            QueryFullProcessImageNameW(handle.as_raw_handle(), 0, path.as_mut_ptr(), &mut length)
        } == 0
        {
            return Err(std::io::Error::last_os_error())
                .context("query private startup listener image");
        }
        let actual = String::from_utf16(&path[..length as usize])?;
        ready |= image
            .as_os_str()
            .eq_ignore_ascii_case(std::ffi::OsStr::new(&actual));
    }
    Ok(ready)
}

/// Retain the query-only identity behind every selected kernel listener.
pub(super) struct Snapshot {
    started: u64,
    completed: u64,
    pub listeners: Vec<Listener>,
    owners: std::collections::BTreeMap<u32, Owner>,
}

struct Owner {
    birth: u64,
    image: std::path::PathBuf,
    handle: std::os::windows::io::OwnedHandle,
}

#[derive(Debug)]
struct ListenerOwnerUnavailable(u32);

#[derive(Debug)]
pub(super) struct ListenerSnapshotChanged;

impl std::fmt::Display for ListenerSnapshotChanged {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("listener ownership changed during handle capture")
    }
}

impl std::error::Error for ListenerSnapshotChanged {}

impl std::fmt::Display for ListenerOwnerUnavailable {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "listener PID {} could not be bound to a live handle",
            self.0
        )
    }
}

impl std::error::Error for ListenerOwnerUnavailable {}

fn require_live_listener_handle(
    raw: windows_sys::Win32::Foundation::HANDLE,
    pid: u32,
) -> Result<()> {
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;

    match unsafe { WaitForSingleObject(raw, 0) } {
        WAIT_OBJECT_0 => Err(ListenerOwnerUnavailable(pid).into()),
        WAIT_TIMEOUT => Ok(()),
        _ => Err(std::io::Error::last_os_error()).context("check original listener liveness"),
    }
}

pub(super) fn abandoned_listener_sample(
    error: &anyhow::Error,
    ports: &[u16],
    settle: Duration,
) -> Result<bool> {
    let Some(gone) = error.downcast_ref::<ListenerOwnerUnavailable>() else {
        return Ok(false);
    };
    let deadline = Instant::now() + settle;
    loop {
        if selected(ports)?
            .iter()
            .all(|listener| listener.pid != gone.0)
        {
            return Ok(true);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(false);
        }
        std::thread::sleep(remaining.min(Duration::from_millis(25)));
    }
}

pub(super) fn recover_startup_helper_image(
    pid: u32,
    cim_birth: u64,
    job: &super::quarantine::BootstrapJob,
    image: &std::path::Path,
) -> Result<std::path::PathBuf> {
    let owner = Owner::bind(pid, job, &[image])?;
    ensure!(
        (cim_birth..=cim_birth.saturating_add(9)).contains(&owner.birth) && !owner.exited()?,
        "startup helper image does not belong to the live original CIM process"
    );
    Ok(owner.image)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum JobPidState {
    Unavailable,
    BirthMismatch,
    LiveOriginal,
    ExitedOriginal,
    LiveOutside,
    ExitedUnproved,
}

impl JobPidState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::BirthMismatch => "birth mismatch",
            Self::LiveOriginal => "live original Job",
            Self::ExitedOriginal => "exited original Job",
            Self::LiveOutside => "live outside original Job",
            Self::ExitedUnproved => "exited; membership unproved",
        }
    }
}

// A query-only, birth-checked diagnosis. Never grants authority to a PID.
pub(super) fn job_pid_diagnostic(
    pid: u32,
    cim_birth: u64,
    job: &super::quarantine::BootstrapJob,
) -> JobPidState {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        WaitForSingleObject,
    };

    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if raw.is_null() {
        return JobPidState::Unavailable;
    }
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    let [mut birth, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
    if unsafe {
        GetProcessTimes(
            handle.as_raw_handle(),
            &mut birth,
            &mut end,
            &mut kernel,
            &mut user,
        )
    } == 0
    {
        return JobPidState::Unavailable;
    }
    if !(cim_birth..=cim_birth.saturating_add(9)).contains(&filetime_ticks(birth)) {
        return JobPidState::BirthMismatch;
    }
    let exited = match unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) } {
        WAIT_OBJECT_0 => true,
        WAIT_TIMEOUT => false,
        _ => return JobPidState::Unavailable,
    };
    match (job.contains(handle.as_raw_handle()), exited) {
        (Ok(true), false) => JobPidState::LiveOriginal,
        (Ok(true), true) => JobPidState::ExitedOriginal,
        (Ok(false), false) => JobPidState::LiveOutside,
        (Ok(false), true) => JobPidState::ExitedUnproved,
        (Err(_), _) => JobPidState::Unavailable,
    }
}

/// Query-only original handles for the one helper allowed to interrupt startup.
pub(super) struct HelperSnapshot {
    started: u64,
    owners: std::collections::BTreeMap<u32, Owner>,
}

pub(super) struct HelperTracker {
    stop: std::sync::mpsc::Sender<()>,
    thread: std::thread::JoinHandle<Result<HelperSnapshot>>,
}

impl HelperTracker {
    pub fn start(job: &super::quarantine::BootstrapJob, image: &std::path::Path) -> Result<Self> {
        use std::sync::mpsc::RecvTimeoutError;
        use std::time::Duration;

        let mut snapshot = HelperSnapshot::capture(job, image)?;
        let job = job.duplicate_for_query()?;
        let image = image.to_owned();
        let (stop, receiver) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("managed Job helper observation".into())
            .spawn(move || {
                loop {
                    match receiver.recv_timeout(Duration::from_millis(25)) {
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => return Ok(snapshot),
                        Err(RecvTimeoutError::Timeout) => snapshot.sample(&job, &image)?,
                    }
                }
            })
            .context("start original Job helper observer")?;
        Ok(Self { stop, thread })
    }

    pub fn finish(self) -> Result<HelperSnapshot> {
        // Dropping the controller does not leave a sampler running: disconnect
        // is terminal as well. A failed sampler never admits the failed CIM.
        let _ = self.stop.send(());
        self.thread
            .join()
            .map_err(|_| anyhow::anyhow!("original Job helper observer panicked"))?
    }
}

impl HelperSnapshot {
    pub(super) fn capture(
        job: &super::quarantine::BootstrapJob,
        image: &std::path::Path,
    ) -> Result<Self> {
        let mut sample = Self {
            started: filetime_now(),
            owners: std::collections::BTreeMap::new(),
        };
        sample.sample(job, image)?;
        Ok(sample)
    }

    fn sample(
        &mut self,
        job: &super::quarantine::BootstrapJob,
        image: &std::path::Path,
    ) -> Result<()> {
        for pid in job.process_ids()? {
            if self.owners.contains_key(&pid) {
                continue;
            }
            if let Ok(owner) = Owner::bind(pid, job, &[image]) {
                ensure!(
                    self.owners.len() < 256,
                    "retained original Job helper bound"
                );
                self.owners.insert(pid, owner);
            }
        }
        Ok(())
    }

    fn matching_owner(&self, pid: u32, cim_birth: u64) -> Option<&Owner> {
        self.owners
            .get(&pid)
            .filter(|owner| (cim_birth..=cim_birth.saturating_add(9)).contains(&owner.birth))
    }

    pub fn proved_exit(&self, pid: u32, cim_birth: u64) -> Result<bool> {
        match self.matching_owner(pid, cim_birth) {
            Some(owner) => owner.exited_in(self.started, filetime_now()),
            None => Ok(false),
        }
    }

    pub fn is_original_helper(&self, row: &super::CensusIdentity) -> bool {
        self.matching_owner(row.pid, row.birth_filetime)
            .is_some_and(|owner| {
                owner
                    .image
                    .as_os_str()
                    .eq_ignore_ascii_case(row.executable.as_os_str())
            })
    }
}

impl Snapshot {
    pub fn capture(
        ports: &[u16],
        job: &super::quarantine::BootstrapJob,
        pinned: &[&std::path::Path],
        phase: &'static str,
    ) -> Result<Self> {
        use std::collections::{BTreeMap, BTreeSet};

        let started = filetime_now();
        let listeners = selected(ports)?;
        let pids: BTreeSet<_> = listeners.iter().map(|listener| listener.pid).collect();
        let owners = pids
            .into_iter()
            .map(|pid| {
                let listener = listeners
                    .iter()
                    .find(|row| row.pid == pid)
                    .context("selected port missing")?;
                let owner = Owner::bind(pid, job, pinned)
                    .map_err(|error| {
                        if error
                            .downcast_ref::<std::io::Error>()
                            .and_then(std::io::Error::raw_os_error)
                            == Some(ERROR_ACCESS_DENIED as i32)
                        {
                            // The caller can discard this entire sample only
                            // after a fresh scan no longer lists this PID.
                            error.context(ListenerOwnerUnavailable(pid))
                        } else {
                            error
                        }
                    })
                    .with_context(|| {
                        super::listener_failure(
                            listener,
                            phase,
                            "original handle, exact image or Job unproved",
                        )
                    })?;
                Ok((pid, owner))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let confirmed = selected(ports)?;
        let keys = |rows: &[Listener]| {
            rows.iter()
                .map(|row| (row.port, row.pid))
                .collect::<BTreeSet<_>>()
        };
        if keys(&listeners) != keys(&confirmed)
            || owners.values().any(|owner| owner.birth > started)
        {
            return Err(ListenerSnapshotChanged.into());
        }
        let completed = filetime_now();
        ensure!(started <= completed, "listener capture clock reversed");
        Ok(Self {
            started,
            completed,
            listeners,
            owners,
        })
    }

    pub fn born_since(&self, before: &Self, pid: u32) -> Result<bool> {
        ensure!(
            before.started <= self.started,
            "listener observation clock reversed"
        );
        let Some(new) = self.owners.get(&pid) else {
            return Ok(false);
        };
        if let Some(old) = before.owners.get(&pid)
            && (old.birth == new.birth || !old.exited_in(before.started, self.completed)?)
        {
            return Ok(false);
        }
        Ok(new.birth > before.started)
    }

    pub fn exited_before(&self, after: &Self, pid: u32) -> Result<bool> {
        ensure!(
            self.started <= after.started,
            "listener observation clock reversed"
        );
        let Some(old) = self.owners.get(&pid) else {
            return Ok(false);
        };
        if after
            .owners
            .get(&pid)
            .is_some_and(|new| new.birth == old.birth)
        {
            return Ok(false);
        }
        old.exited_in(self.started, after.completed)
    }

    pub fn owner_image_matches(&self, pid: u32, image: &std::path::Path) -> bool {
        self.owners.get(&pid).is_some_and(|owner| {
            owner
                .image
                .as_os_str()
                .eq_ignore_ascii_case(image.as_os_str())
        })
    }

    pub fn require_identity(&self, row: &super::CensusIdentity) -> Result<()> {
        let owner = self
            .owners
            .get(&row.pid)
            .context("selected listener original handle missing")?;
        ensure!(
            (row.birth_filetime..=row.birth_filetime.saturating_add(9)).contains(&owner.birth)
                && owner
                    .image
                    .as_os_str()
                    .eq_ignore_ascii_case(row.executable.as_os_str()),
            "selected listener original birth or image changed"
        );
        Ok(())
    }

    pub fn require_live(
        &self,
        phase: &'static str,
        omitted: &std::collections::BTreeSet<u32>,
    ) -> Result<()> {
        for listener in &self.listeners {
            if !omitted.contains(&listener.pid) && self.owners[&listener.pid].exited()? {
                return Err(super::listener_failure(
                    listener,
                    phase,
                    "original owner exited before dispatch",
                )
                .into());
            }
        }
        Ok(())
    }
}

impl Owner {
    fn bind(
        pid: u32,
        job: &super::quarantine::BootstrapJob,
        pinned: &[&std::path::Path],
    ) -> Result<Self> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{
            GetProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
        };
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        };
        if raw.is_null() {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                return Err(error).context(ListenerOwnerUnavailable(pid));
            }
            return Err(error).context("retain selected listener owner");
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        let raw = handle.as_raw_handle();
        require_live_listener_handle(raw, pid)?;
        let owned = unsafe { GetProcessId(raw) } == pid && job.contains(raw)?;
        if !owned {
            require_live_listener_handle(raw, pid)?;
            bail!("selected listener is outside the original Job");
        }
        let [mut birth, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
        if unsafe { GetProcessTimes(raw, &mut birth, &mut end, &mut kernel, &mut user) } == 0 {
            let error = std::io::Error::last_os_error();
            require_live_listener_handle(raw, pid)?;
            return Err(error).context("query selected listener original birth");
        }
        let birth = filetime_ticks(birth);
        ensure!(
            birth > 0 && birth <= filetime_now(),
            "selected listener birth unavailable"
        );
        let mut path = vec![0u16; 32768];
        let mut length = path.len() as u32;
        if unsafe { QueryFullProcessImageNameW(raw, 0, path.as_mut_ptr(), &mut length) } == 0 {
            let error = std::io::Error::last_os_error();
            require_live_listener_handle(raw, pid)?;
            return Err(error).context("query selected listener image");
        }
        require_live_listener_handle(raw, pid)?;
        let path = String::from_utf16(&path[..length as usize])?;
        ensure!(
            pinned.iter().any(|image| image
                .as_os_str()
                .eq_ignore_ascii_case(std::ffi::OsStr::new(&path))),
            "selected listener image is outside the exact platform cohort"
        );
        Ok(Self {
            birth,
            image: path.into(),
            handle,
        })
    }

    fn exited_in(&self, lower: u64, upper: u64) -> Result<bool> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetProcessTimes;
        if !self.exited()? {
            return Ok(false);
        }
        let [mut birth, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
        if unsafe {
            GetProcessTimes(
                self.handle.as_raw_handle(),
                &mut birth,
                &mut end,
                &mut kernel,
                &mut user,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error())
                .context("query selected listener original exit");
        }
        let exit = filetime_ticks(end);
        Ok(lower < exit && exit <= upper)
    }

    fn exited(&self) -> Result<bool> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        match unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(std::io::Error::last_os_error()).context("observe original listener exit"),
        }
    }
}

fn filetime_now() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    let mut time = FILETIME::default();
    unsafe { GetSystemTimePreciseAsFileTime(&mut time) };
    filetime_ticks(time)
}

fn filetime_ticks(time: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn owner_table(family: u32) -> Result<Vec<u32>> {
    let mut size = 16 * 1024u32;
    for _ in 0..4 {
        ensure!(
            (4..=8 * 1024 * 1024).contains(&size),
            "unexpected TCP table size"
        );
        let mut words = vec![0u32; (size as usize).div_ceil(4)];
        // All fields of these two OWNER_PID table layouts are DWORD-aligned.
        // The API can grow the requested byte count when sockets change.
        let status = unsafe {
            GetExtendedTcpTable(
                words.as_mut_ptr().cast(),
                &mut size,
                0,
                family,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        match status {
            NO_ERROR => {
                words.truncate(size as usize / 4);
                return Ok(words);
            }
            ERROR_INSUFFICIENT_BUFFER => continue,
            other => {
                return Err(std::io::Error::from_raw_os_error(other as i32))
                    .context("read kernel TCP listener owners");
            }
        }
    }
    bail!("TCP listener table changed repeatedly")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn startup_wait_refuses_matching_image_outside_the_original_job() -> Result<()> {
        let socket = TcpListener::bind("127.0.0.1:0")?;
        let port = socket.local_addr()?.port();
        let job = super::super::quarantine::BootstrapJob::new()?;
        let error = has_job_image(&[port], &job, &std::env::current_exe()?).unwrap_err();
        assert_eq!(error.to_string(), "startup listener outside original Job");
        Ok(())
    }

    #[test]
    fn retained_listener_snapshot_refuses_live_owner_outside_job() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let image = std::env::current_exe()?;
        let other_job = super::super::quarantine::BootstrapJob::new()?;
        let failure = Snapshot::capture(&[port], &other_job, &[image.as_path()], "unit test")
            .err()
            .context("live foreign owner was accepted")?;
        let diagnostic = format!("{failure:#}");
        ensure!(diagnostic.contains("outside the original Job"));
        ensure!(diagnostic.contains(&format!("port {port}")));
        assert!(!abandoned_listener_sample(
            &failure,
            &[port],
            Duration::ZERO
        )?);
        Ok(())
    }

    #[test]
    fn interrupted_sample_is_discarded_only_after_its_listener_disappears() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let failure = anyhow::Error::from(std::io::Error::from_raw_os_error(
            ERROR_ACCESS_DENIED as i32,
        ))
        .context(ListenerOwnerUnavailable(std::process::id()));
        assert!(!abandoned_listener_sample(
            &failure,
            &[port],
            Duration::ZERO
        )?);
        let closing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(listener);
        });
        assert!(abandoned_listener_sample(
            &failure,
            &[port],
            Duration::from_secs(2)
        )?);
        closing.join().unwrap();
        Ok(())
    }

    #[test]
    fn completed_process_handle_cannot_bind_an_earlier_listener_sample() -> Result<()> {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

        let mut child =
            std::process::Command::new(super::super::system_directory()?.join("cmd.exe"))
                .args(["/d", "/c", "exit", "0"])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?;
        let pid = child.id();
        assert!(child.wait()?.success());
        let error = require_live_listener_handle(child.as_raw_handle(), pid).unwrap_err();
        assert_eq!(
            error.downcast_ref::<ListenerOwnerUnavailable>().unwrap().0,
            pid
        );
        Ok(())
    }

    #[test]
    fn both_loopback_families_report_the_original_listener_pid() -> Result<()> {
        let ipv4 = TcpListener::bind("127.0.0.1:0")?;
        let ipv6 = TcpListener::bind("[::1]:0")?;
        for socket in [&ipv4, &ipv6] {
            let port = socket.local_addr()?.port();
            let rows = selected(&[port])?;
            assert!(rows.iter().all(|row| row.port == port));
            assert!(rows.iter().any(|row| row.pid == std::process::id()));
        }
        Ok(())
    }
}
