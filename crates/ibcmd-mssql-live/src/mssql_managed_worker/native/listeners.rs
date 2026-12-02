use std::mem::{offset_of, size_of};

use anyhow::{Context, Result, bail, ensure};
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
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
            if error.raw_os_error()
                == Some(windows_sys::Win32::Foundation::ERROR_INVALID_PARAMETER as i32)
            {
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

/// A query-only kernel proof to discard an asynchronous sample, not to
/// authorize a listener. The caller must take a wholly fresh census pair.
pub(super) fn is_new_job_image(
    pid: u32,
    census_completed: u64,
    job: &super::quarantine::BootstrapJob,
    image: &std::path::Path,
) -> Result<bool> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{FILETIME, WAIT_TIMEOUT};
    use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows_sys::Win32::System::Threading::{
        GetProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
    };

    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return Ok(false);
    }
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let raw = handle.as_raw_handle();
    if unsafe { GetProcessId(raw) } != pid
        || unsafe { WaitForSingleObject(raw, 0) } != WAIT_TIMEOUT
        || !job.contains(raw)?
    {
        return Ok(false);
    }
    let [mut birth, mut end, mut kernel, mut user, mut observed] = [FILETIME::default(); 5];
    if unsafe { GetProcessTimes(raw, &mut birth, &mut end, &mut kernel, &mut user) } == 0 {
        return Err(std::io::Error::last_os_error()).context("query new listener birth");
    }
    unsafe { GetSystemTimePreciseAsFileTime(&mut observed) };
    let ticks =
        |value: FILETIME| (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime);
    if !(census_completed < ticks(birth) && ticks(birth) <= ticks(observed)) {
        return Ok(false);
    }
    let mut path = vec![0u16; 32768];
    let mut length = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(raw, 0, path.as_mut_ptr(), &mut length) } == 0 {
        return Err(std::io::Error::last_os_error()).context("query new listener image");
    }
    let path = String::from_utf16(&path[..length as usize])?;
    Ok(image
        .as_os_str()
        .eq_ignore_ascii_case(std::ffi::OsStr::new(&path))
        && unsafe { WaitForSingleObject(raw, 0) } == WAIT_TIMEOUT)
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
