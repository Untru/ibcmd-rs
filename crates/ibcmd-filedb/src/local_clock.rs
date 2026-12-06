//! Native File apply stamps a wall-clock calendar value, not UTC. The safe
//! public Timestamp API wraps the same OS local-time sources on both hosts.
#![allow(unsafe_code)]

use crate::{Error, Result, Timestamp};

fn timestamp(parts: [u32; 6]) -> Result<Timestamp> {
    let [year, month, day, hour, minute, second] = parts;
    Timestamp::new(year, month, day, hour, minute, second)
        .ok_or_else(|| Error::Refused("invalid local publication clock".into()))
}

#[cfg(windows)]
pub(crate) fn now() -> Result<Timestamp> {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        millisecond: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut value = std::mem::MaybeUninit::<SystemTime>::uninit();
    // SAFETY: SYSTEMTIME consists of eight consecutive WORDs. GetLocalTime
    // initializes that complete output structure and retains no pointer.
    unsafe { GetLocalTime(value.as_mut_ptr()) };
    let value = unsafe { value.assume_init() };
    timestamp(
        [
            value.year,
            value.month,
            value.day,
            value.hour,
            value.minute,
            value.second,
        ]
        .map(u32::from),
    )
}

#[cfg(unix)]
pub(crate) fn now() -> Result<Timestamp> {
    let utc = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Error::Refused("local publication clock predates system epoch".into()))?;
    let seconds: libc::time_t = utc
        .as_secs()
        .try_into()
        .map_err(|_| Error::Refused("local publication clock outside time_t range".into()))?;
    let mut value = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: input and caller-owned output are valid, non-overlapping
    // pointers. localtime_r writes the tm on success and retains neither.
    if unsafe { libc::localtime_r(&seconds, value.as_mut_ptr()) }.is_null() {
        return Err(Error::Refused("cannot read local publication clock".into()));
    }
    let value = unsafe { value.assume_init() };
    let parts = [
        value.tm_year.checked_add(1900),
        value.tm_mon.checked_add(1),
        Some(value.tm_mday),
        Some(value.tm_hour),
        Some(value.tm_min),
        Some(value.tm_sec),
    ];
    let parts = parts.map(|part| part.and_then(|part| u32::try_from(part).ok()));
    let [
        Some(year),
        Some(month),
        Some(day),
        Some(hour),
        Some(minute),
        Some(second),
    ] = parts
    else {
        return Err(Error::Refused(
            "invalid local publication clock fields".into(),
        ));
    };
    timestamp([year, month, day, hour, minute, second])
}

#[cfg(not(any(windows, unix)))]
pub(crate) fn now() -> Result<Timestamp> {
    Err(Error::Refused(
        "local publication clock is not implemented on this OS".into(),
    ))
}
