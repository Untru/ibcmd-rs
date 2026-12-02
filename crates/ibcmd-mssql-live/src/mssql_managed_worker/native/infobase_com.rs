//! Exact 8.3.27.2342 COM administration. The worker's short registration
//! inventory alone cannot authenticate an infobase. Full fields and the
//! privileged GetInfoBaseConnections call are both required.
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use windows_sys::Win32::Foundation::{
    FreeLibrary, HMODULE, SysAllocStringLen, SysFreeString, SysStringLen,
};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize, SAFEARRAY,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Ole::{
    SafeArrayDestroy, SafeArrayGetDim, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound,
};
use windows_sys::Win32::System::Variant::{VARIANT, VT_DISPATCH, VT_UNKNOWN, VariantClear};
use windows_sys::core::{BSTR, GUID, HRESULT};

use crate::mssql_platform_profile::ManagedPhysicalRegistration;

type RawCom = *mut c_void;
type ComOut = *mut RawCom;

const CONNECTOR: GUID = GUID::from_u128(0x181e893d_73a4_4722_b61d_d604b3d67d47);
const CLASS_FACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
const CONNECTOR_3: GUID = GUID::from_u128(0x2ff2245e_c604_45bd_ac16_19b1f64bd9a4);
const INFOBASE_INFO: GUID = GUID::from_u128(0x94ffc9f2_286c_480c_bb80_a20d8e8e1464);

// Slots below are for x64, read from the measured connector's embedded type
// library. Never dispatch against a caller-provided version or arbitrary DLL.
const CONNECT_WORKING_PROCESS: usize = 14;
const ADD_AUTHENTICATION: usize = 7;
const GET_INFOBASES: usize = 8;
const GET_INFOBASE_CONNECTIONS: usize = 9;
const AUTHENTICATE_ADMIN: usize = 15;
const INFOBASE_NAME: usize = 7;
const INFOBASE_DBMS: usize = 11;
const INFOBASE_DB_SERVER: usize = 13;
const INFOBASE_DB_NAME: usize = 15;

const CREATE_INFOBASE_INFO: usize = 10;
const CREATE_INFOBASE: usize = 11;
const SET_DB_USER: usize = 18;
const SET_DB_PASSWORD: usize = 20;
const SET_LOCALE: usize = 24;
const GET_SCHEDULED_JOBS_DENIED: usize = 39;
const SET_SCHEDULED_JOBS_DENIED: usize = 40;

pub(super) struct Registration {
    pub server: String,
    pub database: String,
    pub sql_user: String,
    pub sql_password: String,
}

impl Drop for Registration {
    fn drop(&mut self) {
        scrub(unsafe { self.sql_password.as_bytes_mut() });
    }
}

pub(super) enum Operation {
    Read,
    Register(Registration),
}

pub(super) enum Outcome {
    Read(ManagedPhysicalRegistration),
    Registered,
}

pub(super) struct Request {
    pub dll: PathBuf,
    pub port: u16,
    pub cluster_user: String,
    pub cluster_password: String,
    pub infobase_user: String,
    pub infobase_password: String,
}

impl Drop for Request {
    fn drop(&mut self) {
        for secret in [&mut self.cluster_password, &mut self.infobase_password] {
            // Zero is valid UTF-8. These are our owned copies.
            scrub(unsafe { secret.as_bytes_mut() });
        }
    }
}

pub(super) struct Call {
    thread: Option<JoinHandle<()>>,
    receive: Receiver<Result<Outcome>>,
}

impl Call {
    pub fn spawn(input: Request, operation: Operation, deadline: Instant) -> Result<Self> {
        let (send, receive) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("managed-infobase-com".into())
            .spawn(move || {
                let result = administer(&input, &operation, deadline);
                drop(operation);
                drop(input);
                let _ = send.send(result);
            })
            .context("start owned infobase administrative operation")?;
        Ok(Self {
            thread: Some(thread),
            receive,
        })
    }

    /// The outer error means the original operation is unproved. Its caller
    /// keeps this Call and the original network permission, with no retry.
    pub fn complete(&mut self, deadline: Instant) -> Result<Result<Outcome>> {
        ensure!(
            Instant::now() < deadline,
            "infobase administrative deadline"
        );
        let result = self
            .receive
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .context("original infobase administrative result unproved")?;
        let original = self
            .thread
            .as_ref()
            .context("missing original COM thread")?;
        while !original.is_finished() {
            ensure!(
                Instant::now() < deadline,
                "original infobase COM thread did not exit"
            );
            thread::sleep(Duration::from_millis(1));
        }
        ensure!(
            Instant::now() < deadline,
            "infobase administrative deadline"
        );
        let thread = self.thread.take().context("missing original COM thread")?;
        thread
            .join()
            .map_err(|_| anyhow::anyhow!("original infobase COM thread panicked"))?;
        ensure!(
            Instant::now() < deadline,
            "infobase administrative deadline"
        );
        Ok(result)
    }
}

fn administer(request: &Request, operation: &Operation, deadline: Instant) -> Result<Outcome> {
    ensure!(
        cfg!(target_arch = "x86_64"),
        "measured infobase administration requires x64"
    );
    ensure!(
        Instant::now() < deadline,
        "infobase COM deadline before dispatch"
    );
    let library = Library::open(&request.dll)?;
    let hr = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
    ensure!(
        hr >= 0,
        "initialize local COM apartment: 0x{:08X}",
        hr as u32
    );
    let _apartment = Apartment;
    let export = unsafe { GetProcAddress(library.0, c"DllGetClassObject".as_ptr().cast()) }
        .context("signed COM connector has no class factory")?;
    let make_factory: unsafe extern "system" fn(*const GUID, *const GUID, ComOut) -> HRESULT =
        unsafe { std::mem::transmute(export) };
    let mut factory = Com::default();
    checked(
        unsafe { make_factory(&CONNECTOR, &CLASS_FACTORY, &mut factory.0) },
        "COM class factory",
    )?;
    let create: unsafe extern "system" fn(RawCom, RawCom, *const GUID, ComOut) -> HRESULT =
        unsafe { std::mem::transmute(factory.slot(3)?) };
    let mut connector = Com::default();
    checked(
        unsafe { create(factory.0, null_mut(), &CONNECTOR_3, &mut connector.0) },
        "typed COM connector",
    )?;
    let endpoint = Bstr::new(&format!("127.0.0.1:{}", request.port))?;
    let connect: unsafe extern "system" fn(RawCom, BSTR, ComOut) -> HRESULT =
        unsafe { std::mem::transmute(connector.slot(CONNECT_WORKING_PROCESS)?) };
    let mut worker = Com::default();
    checked(
        unsafe { connect(connector.0, endpoint.0, &mut worker.0) },
        "connect to owned working process",
    )?;
    worker.credentials(
        AUTHENTICATE_ADMIN,
        &request.cluster_user,
        &request.cluster_password,
    )?;
    ensure!(
        Instant::now() < deadline,
        "infobase COM deadline before operation"
    );
    match operation {
        Operation::Read => read(&worker, request).map(Outcome::Read),
        Operation::Register(registration) => {
            register(&worker, registration, deadline)?;
            Ok(Outcome::Registered)
        }
    }
}

fn register(worker: &Com, registration: &Registration, deadline: Instant) -> Result<()> {
    let descriptor: unsafe extern "system" fn(RawCom, ComOut) -> HRESULT =
        unsafe { std::mem::transmute(worker.slot(CREATE_INFOBASE_INFO)?) };
    let mut target = Com::default();
    checked(
        unsafe { descriptor(worker.0, &mut target.0) },
        "create infobase descriptor",
    )?;
    for (field, value) in [
        (INFOBASE_NAME + 1, registration.database.as_str()),
        (INFOBASE_DBMS + 1, "MSSQLServer"),
        (INFOBASE_DB_SERVER + 1, registration.server.as_str()),
        (INFOBASE_DB_NAME + 1, registration.database.as_str()),
        (SET_DB_USER, registration.sql_user.as_str()),
        (SET_DB_PASSWORD, registration.sql_password.as_str()),
        (SET_LOCALE, "ru_RU"),
    ] {
        target.set_property(field, value)?;
    }
    let scheduled: unsafe extern "system" fn(RawCom, i16) -> HRESULT =
        unsafe { std::mem::transmute(target.slot(SET_SCHEDULED_JOBS_DENIED)?) };
    checked(
        unsafe { scheduled(target.0, -1) },
        "deny scheduled jobs for managed infobase",
    )?;
    let create: unsafe extern "system" fn(RawCom, RawCom, i32) -> HRESULT =
        unsafe { std::mem::transmute(worker.slot(CREATE_INFOBASE)?) };
    ensure!(
        Instant::now() < deadline,
        "infobase COM deadline before registration"
    );
    // Mode zero registers an existing database; it does not create one.
    checked(
        unsafe { create(worker.0, target.0, 0) },
        "register existing managed infobase",
    )
}

fn read(worker: &Com, request: &Request) -> Result<ManagedPhysicalRegistration> {
    worker.credentials(
        ADD_AUTHENTICATION,
        &request.infobase_user,
        &request.infobase_password,
    )?;

    let list: unsafe extern "system" fn(RawCom, *mut *mut SAFEARRAY) -> HRESULT =
        unsafe { std::mem::transmute(worker.slot(GET_INFOBASES)?) };
    let mut array = Array::default();
    checked(
        unsafe { list(worker.0, &mut array.0) },
        "read sole worker infobase",
    )?;
    let (lo, hi) = array.bounds()?;
    ensure!(lo == hi, "worker did not return one registration");
    let mut value = Variant(VARIANT::default());
    checked(
        unsafe { SafeArrayGetElement(array.0, &lo, (&raw mut value.0).cast()) },
        "get sole worker infobase",
    )?;
    let item = value.infobase()?;

    let connections: unsafe extern "system" fn(RawCom, RawCom, *mut *mut SAFEARRAY) -> HRESULT =
        unsafe { std::mem::transmute(worker.slot(GET_INFOBASE_CONNECTIONS)?) };
    let mut connections_out = Array::default();
    // AddAuthentication returning S_OK does not prove a valid password.
    checked(
        unsafe { connections(worker.0, item.0, &mut connections_out.0) },
        "infobase administrative authentication refused",
    )?;
    let (lo, hi) = connections_out.bounds()?;
    ensure!(
        (0..=1024).contains(&(i64::from(hi) - i64::from(lo) + 1)),
        "worker connection count exceeds bound"
    );
    Ok(ManagedPhysicalRegistration {
        name: item.property(INFOBASE_NAME)?,
        dbms: item.property(INFOBASE_DBMS)?,
        server: item.property(INFOBASE_DB_SERVER)?,
        database: item.property(INFOBASE_DB_NAME)?,
        scheduled_jobs_denied: item.boolean(GET_SCHEDULED_JOBS_DENIED)?,
    })
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Library(HMODULE);
impl Library {
    fn open(path: &Path) -> Result<Self> {
        // The hardened loader flags require a Windows-separated absolute path.
        let path = path.components().collect::<PathBuf>();
        let wide = path.as_os_str().encode_wide().collect::<Vec<_>>();
        ensure!(!wide.contains(&0), "invalid pinned COM connector path");
        let wide = wide.into_iter().chain([0]).collect::<Vec<_>>();
        let handle = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if handle.is_null() {
            return Err(std::io::Error::last_os_error()).context("load exact pinned COM connector");
        }
        Ok(Self(handle))
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        // The native COM runtime may retain module-global state between
        // apartments. Unload only when the vendor's COM contract permits it.
        if let Some(export) = unsafe { GetProcAddress(self.0, c"DllCanUnloadNow".as_ptr().cast()) }
        {
            let can_unload: unsafe extern "system" fn() -> HRESULT =
                unsafe { std::mem::transmute(export) };
            if unsafe { can_unload() } == 0 {
                unsafe { FreeLibrary(self.0) };
            }
        }
    }
}

#[derive(Default)]
struct Com(RawCom);
impl Com {
    fn slot(&self, slot: usize) -> Result<*const c_void> {
        ensure!(!self.0.is_null(), "exact COM interface absent");
        let vtable = unsafe { *self.0.cast::<*const *const c_void>() };
        ensure!(!vtable.is_null(), "exact COM method table absent");
        let entry = unsafe { *vtable.add(slot) };
        ensure!(!entry.is_null(), "exact COM method absent");
        Ok(entry)
    }

    fn credentials(&self, slot: usize, user: &str, password: &str) -> Result<()> {
        let call: unsafe extern "system" fn(RawCom, BSTR, BSTR) -> HRESULT =
            unsafe { std::mem::transmute(self.slot(slot)?) };
        let user = Bstr::new(user)?;
        let password = Bstr::new(password)?;
        checked(
            unsafe { call(self.0, user.0, password.0) },
            "native COM credential call",
        )
    }

    fn set_property(&self, slot: usize, value: &str) -> Result<()> {
        let call: unsafe extern "system" fn(RawCom, BSTR) -> HRESULT =
            unsafe { std::mem::transmute(self.slot(slot)?) };
        let value = Bstr::new(value)?;
        checked(
            unsafe { call(self.0, value.0) },
            "set infobase descriptor field",
        )
    }

    fn boolean(&self, slot: usize) -> Result<bool> {
        let call: unsafe extern "system" fn(RawCom, *mut i16) -> HRESULT =
            unsafe { std::mem::transmute(self.slot(slot)?) };
        let mut result = 0;
        checked(
            unsafe { call(self.0, &mut result) },
            "read infobase Boolean field",
        )?;
        match result {
            // 2342 returns 1 for this getter; COM VARIANT_TRUE is -1.
            -1 | 1 => Ok(true),
            0 => Ok(false),
            _ => anyhow::bail!("unexpected native Boolean {result}"),
        }
    }

    fn property(&self, slot: usize) -> Result<String> {
        let call: unsafe extern "system" fn(RawCom, *mut BSTR) -> HRESULT =
            unsafe { std::mem::transmute(self.slot(slot)?) };
        let mut result = Bstr(null());
        checked(
            unsafe { call(self.0, &mut result.0) },
            "read physical registration field",
        )?;
        // These are registration fields, never passwords. Empty fields are
        // refused by the physical binding validation.
        if result.0.is_null() {
            return Ok(String::new());
        }
        let len = unsafe { SysStringLen(result.0) } as usize;
        ensure!(len <= 4096, "physical registration field exceeds bound");
        String::from_utf16(unsafe { std::slice::from_raw_parts(result.0, len) })
            .context("invalid physical registration string")
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if let Ok(release) = self.slot(2) {
            let release: unsafe extern "system" fn(RawCom) -> u32 =
                unsafe { std::mem::transmute(release) };
            unsafe { release(self.0) };
        }
    }
}

struct Bstr(BSTR);
impl Bstr {
    fn new(text: &str) -> Result<Self> {
        let mut utf16 = text.encode_utf16().collect::<Vec<_>>();
        let len = u32::try_from(utf16.len());
        let allocated = len.map(|len| unsafe { SysAllocStringLen(utf16.as_ptr(), len) });
        scrub(&mut utf16);
        let value = allocated.context("native COM credential length exceeds bound")?;
        ensure!(!value.is_null(), "allocate native COM string");
        Ok(Self(value))
    }
}

impl Drop for Bstr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let size = unsafe { SysStringLen(self.0) } as usize;
            scrub(unsafe { std::slice::from_raw_parts_mut(self.0.cast_mut(), size) });
            unsafe { SysFreeString(self.0) };
        }
    }
}

#[derive(Default)]
struct Array(*mut SAFEARRAY);
impl Array {
    fn bounds(&self) -> Result<(i32, i32)> {
        ensure!(
            !self.0.is_null() && unsafe { SafeArrayGetDim(self.0) } == 1,
            "unexpected worker result shape"
        );
        let mut lo = 0;
        let mut hi = 0;
        checked(
            unsafe { SafeArrayGetLBound(self.0, 1, &mut lo) },
            "worker array lower bound",
        )?;
        checked(
            unsafe { SafeArrayGetUBound(self.0, 1, &mut hi) },
            "worker array upper bound",
        )?;
        Ok((lo, hi))
    }
}
impl Drop for Array {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { SafeArrayDestroy(self.0) };
        }
    }
}

struct Variant(VARIANT);
impl Variant {
    fn infobase(&self) -> Result<Com> {
        let raw = unsafe { self.0.Anonymous.Anonymous };
        ensure!(
            matches!(raw.vt, VT_DISPATCH | VT_UNKNOWN),
            "unexpected worker registration type"
        );
        let exposed = std::mem::ManuallyDrop::new(Com(unsafe { raw.Anonymous.punkVal }));
        let query: unsafe extern "system" fn(RawCom, *const GUID, ComOut) -> HRESULT =
            unsafe { std::mem::transmute(exposed.slot(0)?) };
        let mut item = Com::default();
        checked(
            unsafe { query(exposed.0, &INFOBASE_INFO, &mut item.0) },
            "exact worker registration interface",
        )?;
        Ok(item)
    }
}
impl Drop for Variant {
    fn drop(&mut self) {
        unsafe { VariantClear(&mut self.0) };
    }
}

fn scrub<T: Copy + Default>(buffer: &mut [T]) {
    for value in buffer {
        unsafe { std::ptr::write_volatile(value, T::default()) };
    }
}

#[derive(Debug)]
pub(super) struct ComStatus {
    operation: &'static str,
    hresult: HRESULT,
}

impl std::fmt::Display for ComStatus {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            out,
            "{}: HRESULT 0x{:08X}",
            self.operation, self.hresult as u32
        )
    }
}

impl std::error::Error for ComStatus {}

fn checked(hresult: HRESULT, operation: &'static str) -> Result<()> {
    ensure!(hresult == 0, ComStatus { operation, hresult });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_authentication_hresult_exposes_only_protocol_label_and_status() {
        let error = checked(
            0x80004005_u32 as HRESULT,
            "infobase administrative authentication refused",
        )
        .unwrap_err()
        .context("password must not be visible");
        assert_eq!(
            super::super::retained_diagnostic(&error).as_deref(),
            Some("infobase administrative authentication refused: HRESULT 0x80004005")
        );
    }
}
