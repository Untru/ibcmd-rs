use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, FromRawSocket, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use windows_sys::Win32::Foundation::{
    ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::NetworkManagement::WindowsFilteringPlatform::*;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, INVALID_SOCKET, IPPROTO_IPV6, IPPROTO_TCP, IPV6_V6ONLY, SO_EXCLUSIVEADDRUSE,
    SOCK_STREAM, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ERROR, SOL_SOCKET, WSADATA, WSAGetLastError,
    WSAStartup, bind, listen, setsockopt, socket,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{GetSecurityDescriptorLength, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Rpc::RPC_C_AUTHN_WINNT;
use windows_sys::Win32::System::Threading::{
    GetProcessIdOfThread, OpenThread, ResumeThread, THREAD_QUERY_LIMITED_INFORMATION,
    THREAD_SUSPEND_RESUME,
};
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFilesX64, SHGetKnownFolderPath};
use windows_sys::core::GUID;

pub(super) fn installed_vendor_bin() -> Result<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    let hr = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
    if hr < 0 && hr != windows_sys::Win32::Foundation::RPC_E_CHANGED_MODE {
        bail!(
            "Windows Program Files COM initialization failed: 0x{:08X}",
            hr as u32
        );
    }
    let initialized_here = hr >= 0;
    let mut path = null_mut();
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFilesX64, 0, null_mut(), &mut path) };
    let value = if hr >= 0 && !path.is_null() {
        (0..32768)
            .find(|&at| unsafe { *path.add(at) == 0 })
            .map(|len| OsString::from_wide(unsafe { std::slice::from_raw_parts(path, len) }))
    } else {
        None
    };
    unsafe { CoTaskMemFree(path.cast()) };
    if initialized_here {
        unsafe { CoUninitialize() };
    }
    Ok(
        PathBuf::from(value.context("Windows Program Files directory is unproved")?)
            .join("1cv8")
            .join("8.3.27.2342")
            .join("bin"),
    )
}

pub(super) fn reserve_tcp_ports(ports: impl IntoIterator<Item = u16>) -> Result<Vec<TcpListener>> {
    ports
        .into_iter()
        .flat_map(|port| [(AF_INET, port), (AF_INET6, port)])
        .map(|(family, port)| reserve_tcp_port(family, port))
        .collect()
}

fn reserve_tcp_port(family: u16, port: u16) -> Result<TcpListener> {
    static START: OnceLock<i32> = OnceLock::new();
    let status = *START.get_or_init(|| unsafe { WSAStartup(0x0202, &mut WSADATA::default()) });
    if status != 0 {
        return Err(std::io::Error::from_raw_os_error(status))
            .context("initialize managed Winsock reservation");
    }
    let raw = unsafe { socket(i32::from(family), SOCK_STREAM, IPPROTO_TCP) };
    if raw == INVALID_SOCKET {
        return Err(last_socket_error()).context("create managed startup reservation socket");
    }
    // Take ownership before any later option, bind or listen can fail.
    let owned = unsafe { TcpListener::from_raw_socket(raw as _) };
    let enabled = 1i32;
    let set = |level, option| {
        socket_result(unsafe {
            setsockopt(
                raw,
                level,
                option,
                (&raw const enabled).cast(),
                size_of_val(&enabled) as i32,
            )
        })
    };
    set(SOL_SOCKET, SO_EXCLUSIVEADDRUSE).context("set managed exclusive Windows bind")?;
    let result = if family == AF_INET6 {
        set(IPPROTO_IPV6, IPV6_V6ONLY)
            .context("make managed IPv6 reservation independent of IPv4")?;
        let address = SOCKADDR_IN6 {
            sin6_family: family,
            sin6_port: port.to_be(),
            ..Default::default()
        };
        unsafe {
            bind(
                raw,
                (&raw const address).cast(),
                size_of_val(&address) as i32,
            )
        }
    } else {
        let address = SOCKADDR_IN {
            sin_family: family,
            sin_port: port.to_be(),
            ..Default::default()
        };
        unsafe {
            bind(
                raw,
                (&raw const address).cast(),
                size_of_val(&address) as i32,
            )
        }
    };
    socket_result(result)
        .with_context(|| format!("managed startup TCP port {port} is not exclusively vacant"))?;
    socket_result(unsafe { listen(raw, 16) })
        .context("listen on owned managed reservation socket")?;
    Ok(owned)
}

fn last_socket_error() -> std::io::Error {
    std::io::Error::from_raw_os_error(unsafe { WSAGetLastError() })
}

fn socket_result(result: i32) -> std::io::Result<()> {
    if result == SOCKET_ERROR {
        Err(last_socket_error())
    } else {
        Ok(())
    }
}

pub(in crate::mssql_managed_worker) struct BootstrapJob(OwnedHandle);

impl BootstrapJob {
    pub fn new() -> Result<Self> {
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        let job = Self(owned(handle, "managed Job creation")?);
        job.set_process_limits(false)?;
        Ok(job)
    }

    /// Once cold shutdown starts, no new process may run inside this Job.
    /// Windows rejects new associations above the limit, including children
    /// that would have inherited the Job. Existing members remain available
    /// for the ordinary per-handle shutdown proof.
    pub fn seal_for_shutdown(&self) -> Result<()> {
        self.set_process_limits(true)
    }

    fn set_process_limits(&self, sealed: bool) -> Result<()> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if sealed {
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = 0;
        }
        os_result(
            unsafe {
                SetInformationJobObject(
                    self.raw(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    size_of_val(&limits) as u32,
                )
            },
            "set managed Job process limits",
        )
    }

    fn raw(&self) -> HANDLE {
        self.0.as_raw_handle()
    }

    pub fn contains(&self, process: HANDLE) -> Result<bool> {
        let mut in_job = 0;
        os_result(
            unsafe { IsProcessInJob(process, self.raw(), &mut in_job) },
            "managed Job membership",
        )?;
        Ok(in_job != 0)
    }

    pub fn assign(&self, child: &Child) -> Result<()> {
        os_result(
            unsafe { AssignProcessToJobObject(self.raw(), child.as_raw_handle()) },
            "assign suspended native anchor to managed Job",
        )?;
        if !self.contains(child.as_raw_handle())? {
            bail!("original native anchor is outside the managed Job");
        }
        Ok(())
    }

    pub fn duplicate_for_query(&self) -> Result<Self> {
        use windows_sys::Win32::Foundation::DuplicateHandle;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        const JOB_QUERY_ACCESS: u32 = 0x0004;
        let mut duplicate = null_mut();
        let process = unsafe { GetCurrentProcess() };
        os_result(
            unsafe {
                DuplicateHandle(
                    process,
                    self.raw(),
                    process,
                    &mut duplicate,
                    JOB_QUERY_ACCESS,
                    0,
                    0,
                )
            },
            "duplicate original Job for query",
        )?;
        Ok(Self(owned(duplicate, "query-only original Job duplicate")?))
    }

    pub fn process_ids(&self) -> Result<Vec<u32>> {
        // The ABI is two DWORD counts followed by an aligned ULONG_PTR array.
        #[repr(C)]
        struct List {
            assigned: u32,
            count: u32,
            pids: [usize; 128],
        }
        let mut list = List {
            assigned: 0,
            count: 0,
            pids: [0; 128],
        };
        for attempt in 0..8 {
            if attempt != 0 {
                std::thread::sleep(Duration::from_millis(20));
            }
            os_result(
                unsafe {
                    QueryInformationJobObject(
                        self.raw(),
                        JobObjectBasicProcessIdList,
                        (&raw mut list).cast(),
                        size_of_val(&list) as u32,
                        null_mut(),
                    )
                },
                "read original Job process list",
            )?;
            let count = usize::try_from(list.count)?;
            anyhow::ensure!(
                usize::try_from(list.assigned)? <= list.pids.len() && count <= list.pids.len(),
                "original Job PID list exceeds capacity (assigned {}, returned {})",
                list.assigned,
                list.count
            );
            if list.assigned == list.count {
                return list.pids[..count]
                    .iter()
                    .map(|&pid| Ok(u32::try_from(pid)?))
                    .collect();
            }
            // A helper can exit while the kernel fills the list. Only a
            // complete subsequent sample can authorize further progress.
        }
        bail!(
            "complete bounded Job PID list required (assigned {}, returned {})",
            list.assigned,
            list.count
        )
    }

    fn active_process_count(&self) -> Result<u32> {
        let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        os_result(
            unsafe {
                QueryInformationJobObject(
                    self.raw(),
                    JobObjectBasicAccountingInformation,
                    (&raw mut accounting).cast(),
                    size_of_val(&accounting) as u32,
                    null_mut(),
                )
            },
            "managed Job accounting",
        )?;
        Ok(accounting.ActiveProcesses)
    }

    pub fn require_empty(&self) -> Result<()> {
        if self.active_process_count()? != 0 {
            bail!("managed Job still has active processes");
        }
        Ok(())
    }
}

/// CREATE_SUSPENDED guarantees that the primary thread has not executed.
/// Win32's thread census is used only while the original Child handle is live.
pub(in crate::mssql_managed_worker) fn resume_assigned(child: &mut Child) -> Result<()> {
    if child.try_wait()?.is_some() {
        bail!("suspended native anchor exited");
    }
    let snapshot = owned(
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) },
        "suspended native thread census",
    )?;
    let mut row = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut thread = None;
    os_result(
        unsafe { Thread32First(snapshot.as_raw_handle(), &mut row) },
        "suspended native initial thread census",
    )?;
    loop {
        if row.th32OwnerProcessID == child.id() && thread.replace(row.th32ThreadID).is_some() {
            bail!("suspended native anchor has multiple threads");
        }
        row.dwSize = size_of::<THREADENTRY32>() as u32;
        if unsafe { Thread32Next(snapshot.as_raw_handle(), &mut row) } == 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
                return Err(error).context("incomplete suspended native thread census");
            }
            break;
        }
    }
    let thread = owned(
        unsafe {
            OpenThread(
                THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
                0,
                thread.context("suspended native primary thread absent")?,
            )
        },
        "open suspended native primary thread",
    )?;
    if unsafe { GetProcessIdOfThread(thread.as_raw_handle()) } != child.id()
        || child.try_wait()?.is_some()
    {
        bail!("suspended native thread ownership changed");
    }
    if unsafe { ResumeThread(thread.as_raw_handle()) } != 1 {
        bail!("suspended native primary thread resume was not proved");
    }
    Ok(())
}

pub(super) fn create_protected_registry_root(path: &Path) -> Result<File> {
    let descriptor = Descriptor::new("O:BAG:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)")?;
    let attrs = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let path_name = wide_path(path)?;
    os_result(
        unsafe { CreateDirectoryW(path_name.as_ptr(), &attrs) },
        "create managed administrator-only root",
    )?;
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .context("retain protected managed root against rename")
}

pub(super) struct NetworkGate {
    engine: HANDLE,
    sublayer: GUID,
    filters: Vec<u64>,
}

impl NetworkGate {
    pub fn new(ports: impl IntoIterator<Item = u16>, images: &[&Path]) -> Result<Self> {
        let apps = images
            .iter()
            .map(|path| AppId::new(path))
            .collect::<Result<Vec<_>>>()?;
        let sid = Descriptor::new("D:(A;;0x1;;;BA)")?;
        let mut user = FWP_BYTE_BLOB {
            size: unsafe { GetSecurityDescriptorLength(sid.0) },
            data: sid.0.cast(),
        };
        let mut engine = null_mut();
        let session = FWPM_SESSION0 {
            flags: FWPM_SESSION_FLAG_DYNAMIC,
            ..Default::default()
        };
        wfp_result(
            unsafe { FwpmEngineOpen0(null(), RPC_C_AUTHN_WINNT, null(), &session, &mut engine) },
            "open dynamic managed WFP session",
        )?;
        let sublayer = GUID::from_u128(uuid::Uuid::new_v4().as_u128());
        let mut gate = Self {
            engine,
            sublayer,
            filters: Vec::new(),
        };
        let mut name = "ibcmd managed startup"
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>();
        let sub_layer = FWPM_SUBLAYER0 {
            subLayerKey: sublayer,
            displayData: FWPM_DISPLAY_DATA0 {
                name: name.as_mut_ptr(),
                ..Default::default()
            },
            weight: 0xE409,
            ..Default::default()
        };
        wfp_result(
            unsafe { FwpmTransactionBegin0(engine, 0) },
            "begin managed WFP filters",
        )?;
        wfp_result(
            unsafe { FwpmSubLayerAdd0(engine, &sub_layer, null_mut()) },
            "add managed WFP sublayer",
        )?;
        for port in ports {
            for layer in [
                FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            ] {
                for app in &apps {
                    gate.add(
                        sub_layer.subLayerKey,
                        layer,
                        port,
                        false,
                        Some((app.0, &mut user)),
                        &mut name,
                    )?;
                }
                gate.add(sub_layer.subLayerKey, layer, port, false, None, &mut name)?;
            }
            for layer in [
                FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4,
                FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V6,
            ] {
                gate.add(sub_layer.subLayerKey, layer, port, true, None, &mut name)?;
            }
        }
        wfp_result(
            unsafe { FwpmTransactionCommit0(engine) },
            "commit managed WFP filters",
        )?;
        gate.verify()?;
        Ok(gate)
    }

    fn add(
        &mut self,
        sublayer: GUID,
        layer: GUID,
        port: u16,
        inbound: bool,
        allow: Option<(*mut FWP_BYTE_BLOB, *mut FWP_BYTE_BLOB)>,
        name: &mut [u16],
    ) -> Result<()> {
        let mut conditions = vec![
            FWPM_FILTER_CONDITION0 {
                fieldKey: if inbound {
                    FWPM_CONDITION_IP_LOCAL_PORT
                } else {
                    FWPM_CONDITION_IP_REMOTE_PORT
                },
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT16,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint16: port },
                },
            },
            FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_IP_PROTOCOL,
                matchType: FWP_MATCH_EQUAL,
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT8,
                    Anonymous: FWP_CONDITION_VALUE0_0 { uint8: 6 },
                },
            },
            FWPM_FILTER_CONDITION0 {
                fieldKey: FWPM_CONDITION_FLAGS,
                matchType: if inbound {
                    FWP_MATCH_FLAGS_NONE_SET
                } else {
                    FWP_MATCH_FLAGS_ALL_SET
                },
                conditionValue: FWP_CONDITION_VALUE0 {
                    r#type: FWP_UINT32,
                    Anonymous: FWP_CONDITION_VALUE0_0 {
                        uint32: FWP_CONDITION_FLAG_IS_LOOPBACK,
                    },
                },
            },
        ];
        if let Some((app, user)) = allow {
            conditions.extend([
                FWPM_FILTER_CONDITION0 {
                    fieldKey: FWPM_CONDITION_ALE_APP_ID,
                    matchType: FWP_MATCH_EQUAL,
                    conditionValue: FWP_CONDITION_VALUE0 {
                        r#type: FWP_BYTE_BLOB_TYPE,
                        Anonymous: FWP_CONDITION_VALUE0_0 { byteBlob: app },
                    },
                },
                FWPM_FILTER_CONDITION0 {
                    fieldKey: FWPM_CONDITION_ALE_USER_ID,
                    matchType: FWP_MATCH_EQUAL,
                    conditionValue: FWP_CONDITION_VALUE0 {
                        r#type: FWP_SECURITY_DESCRIPTOR_TYPE,
                        Anonymous: FWP_CONDITION_VALUE0_0 { sd: user },
                    },
                },
            ]);
        }
        let filter = FWPM_FILTER0 {
            displayData: FWPM_DISPLAY_DATA0 {
                name: name.as_mut_ptr(),
                ..Default::default()
            },
            layerKey: layer,
            subLayerKey: sublayer,
            weight: FWP_VALUE0 {
                r#type: FWP_UINT8,
                Anonymous: FWP_VALUE0_0 {
                    uint8: if allow.is_some() { 15 } else { 0 },
                },
            },
            numFilterConditions: conditions.len() as u32,
            filterCondition: conditions.as_mut_ptr(),
            action: FWPM_ACTION0 {
                r#type: if allow.is_some() {
                    FWP_ACTION_PERMIT
                } else {
                    FWP_ACTION_BLOCK
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let mut id = 0;
        wfp_result(
            unsafe { FwpmFilterAdd0(self.engine, &filter, null_mut(), &mut id) },
            "add managed WFP filter",
        )?;
        self.filters.push(id);
        Ok(())
    }

    pub fn verify(&self) -> Result<()> {
        for &id in &self.filters {
            let mut filter = null_mut();
            wfp_result(
                unsafe { FwpmFilterGetById0(self.engine, id, &mut filter) },
                "read back managed WFP filter",
            )?;
            if filter.is_null() {
                bail!("managed WFP filter receipt is absent");
            }
            unsafe { FwpmFreeMemory0((&raw mut filter).cast()) }
        }
        Ok(())
    }

    pub fn verify_denies_unlisted(
        &self,
        ports: impl IntoIterator<Item = u16>,
        deadline: Instant,
    ) -> Result<()> {
        // The creator is elevated but deliberately absent from the allowed
        // native image cohort. The caller still owns both reservation sockets.
        for port in ports {
            for address in [
                SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
                SocketAddr::from((Ipv6Addr::LOCALHOST, port)),
            ] {
                let remaining = deadline
                    .checked_duration_since(Instant::now())
                    .filter(|time| !time.is_zero())
                    .context("managed startup deadline exceeded during WFP denial probes")?;
                match TcpStream::connect_timeout(&address, remaining.min(Duration::from_secs(1))) {
                    Err(error) if error.raw_os_error() == Some(10013) => {} // WSAEACCES
                    _ => bail!("managed startup WFP denial was not effective for port {port}"),
                }
            }
        }
        Ok(())
    }

    pub fn close(&mut self) -> Result<()> {
        if !self.engine.is_null() {
            wfp_result(
                unsafe { FwpmEngineClose0(self.engine) },
                "close managed dynamic WFP session",
            )?;
            self.engine = null_mut();
        }
        Ok(())
    }

    pub fn admit_thin_client(
        &mut self,
        ports: impl IntoIterator<Item = u16>,
        image: &Path,
    ) -> Result<()> {
        self.admit_image(ports, image).map(|_| ())
    }

    pub fn admit_image(
        &mut self,
        ports: impl IntoIterator<Item = u16>,
        image: &Path,
    ) -> Result<Vec<u64>> {
        self.verify()?;
        let app = AppId::new(image)?;
        let sid = Descriptor::new("D:(A;;0x1;;;BA)")?;
        let mut user = FWP_BYTE_BLOB {
            size: unsafe { GetSecurityDescriptorLength(sid.0) },
            data: sid.0.cast(),
        };
        let mut name = "ibcmd managed runtime client"
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>();
        wfp_result(
            unsafe { FwpmTransactionBegin0(self.engine, 0) },
            "begin managed client WFP transaction",
        )?;
        let previous_count = self.filters.len();
        let result = (|| {
            for port in ports {
                for layer in [
                    FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                    FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                ] {
                    self.add(
                        self.sublayer,
                        layer,
                        port,
                        false,
                        Some((app.0, &mut user)),
                        &mut name,
                    )?;
                }
            }
            wfp_result(
                unsafe { FwpmTransactionCommit0(self.engine) },
                "commit managed client WFP rules",
            )
        })();
        if result.is_err() {
            unsafe { FwpmTransactionAbort0(self.engine) };
            self.filters.truncate(previous_count);
        }
        result?;
        let admitted = self.filters[previous_count..].to_vec();
        if let Err(error) = self.verify() {
            self.revoke_image(&admitted)?;
            return Err(error);
        }
        Ok(admitted)
    }

    pub fn revoke_image(&mut self, filters: &[u64]) -> Result<()> {
        wfp_result(
            unsafe { FwpmTransactionBegin0(self.engine, 0) },
            "begin managed runtime permit removal",
        )?;
        let result = (|| {
            for id in filters {
                wfp_result(
                    unsafe { FwpmFilterDeleteById0(self.engine, *id) },
                    "remove managed runtime permit",
                )?;
            }
            wfp_result(
                unsafe { FwpmTransactionCommit0(self.engine) },
                "commit managed runtime permit removal",
            )
        })();
        if result.is_err() {
            unsafe { FwpmTransactionAbort0(self.engine) };
        }
        result?;
        self.filters.retain(|id| !filters.contains(id));
        self.verify()
    }
}

impl Drop for NetworkGate {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

struct Descriptor(*mut c_void);

impl Descriptor {
    fn new(sddl: &str) -> Result<Self> {
        let text = sddl.encode_utf16().chain([0]).collect::<Vec<_>>();
        let mut descriptor = null_mut();
        os_result(
            unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    text.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor,
                    null_mut(),
                )
            },
            "managed security descriptor",
        )?;
        Ok(Self(descriptor))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

struct AppId(*mut FWP_BYTE_BLOB);

impl AppId {
    fn new(path: &Path) -> Result<Self> {
        let wide = wide_path(path)?;
        let mut id = null_mut();
        wfp_result(
            unsafe { FwpmGetAppIdFromFileName0(wide.as_ptr(), &mut id) },
            "resolve managed WFP image",
        )?;
        if id.is_null() {
            bail!("managed WFP image identifier is absent");
        }
        Ok(Self(id))
    }
}

impl Drop for AppId {
    fn drop(&mut self) {
        unsafe { FwpmFreeMemory0((&raw mut self.0).cast()) };
    }
}

fn wide_path(path: &Path) -> Result<Vec<u16>> {
    let units = path.as_os_str().encode_wide().collect::<Vec<_>>();
    if units.contains(&0) {
        bail!("managed Windows path contains a null");
    }
    Ok(units.into_iter().chain([0]).collect())
}

fn owned(handle: HANDLE, context: &'static str) -> Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error()).context(context);
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn os_result(result: i32, context: &'static str) -> Result<()> {
    if result == 0 {
        return Err(std::io::Error::last_os_error()).context(context);
    }
    Ok(())
}

fn wfp_result(result: u32, context: &'static str) -> Result<()> {
    if result != 0 {
        bail!("{context} returned 0x{result:08X}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_job_keeps_original_process_and_rejects_late_child() {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;

        let job = BootstrapJob::new().unwrap();
        let shell = std::env::var_os("ComSpec").unwrap();
        let mut anchor = Command::new(shell)
            .args(["/d", "/c"])
            .raw_arg("set /p GO= & cmd.exe /d /c echo child-ran & echo anchor-ran")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_SUSPENDED)
            .spawn()
            .unwrap();
        job.assign(&anchor).unwrap();
        resume_assigned(&mut anchor).unwrap();
        job.seal_for_shutdown().unwrap();
        assert_eq!(job.process_ids().unwrap(), vec![anchor.id()]);
        assert!(job.require_empty().is_err());
        anchor.stdin.take().unwrap().write_all(b"go\r\n").unwrap();
        let output = anchor.wait_with_output().unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "anchor-ran");
        // Waiting for the anchor handle does not wait for Job accounting
        // to retire the process. Only the test waits for that observation.
        // A query error, a surviving process or a late child still fails it.
        let deadline = Instant::now() + Duration::from_secs(2);
        while job.active_process_count().unwrap() != 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        job.require_empty().unwrap();
    }

    #[test]
    fn dual_stack_reservation_refuses_a_bound_port_and_releases_its_own_sockets() {
        for address in [
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            SocketAddr::from((Ipv6Addr::LOCALHOST, 0)),
        ] {
            let occupied = TcpListener::bind(address).unwrap();
            let port = occupied.local_addr().unwrap().port();
            assert!(reserve_tcp_ports([port]).is_err());
            drop(occupied);
            let reservation = reserve_tcp_ports([port]).unwrap();
            assert_eq!(reservation.len(), 2);
            assert!(reserve_tcp_ports([port]).is_err());
            drop(reservation);
            assert!(reserve_tcp_ports([port]).is_ok());
        }
    }
}
