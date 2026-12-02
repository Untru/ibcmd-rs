//! Isolated watchdog for cooperative cancellation inside the Format15 writer.
use std::{
    error::Error,
    fmt,
    process::Command,
    time::{Duration, Instant},
};
#[derive(Debug)]
struct Cancelled;
impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("persistent writer cancellation")
    }
}
impl Error for Cancelled {}
#[test]
fn cancellation_child() {
    if std::env::var_os("IBCMD_MODULE_CANCEL_CHILD").is_none() {
        return;
    }
    let mut calls = 0;
    let error = ibcmd_module_blob::pack_module_blob_bytes_base_free_checked(
        b"text",
        Some(b"info"),
        &mut || {
            calls += 1;
            // The first Format15 sink write follows input/header preparation.
            if calls >= 9 {
                return Err(Cancelled.into());
            }
            Ok(())
        },
    )
    .unwrap_err();
    assert!(
        error.downcast_ref::<Cancelled>().is_some(),
        "lost original cancellation: {error}"
    );
    assert!(calls < 16, "cancelled writes must not retry: {calls}");
}
#[test]
fn persistent_cancellation_during_real_format15_write_returns_promptly() {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "cancellation_child", "--nocapture"])
        .env("IBCMD_MODULE_CANCEL_CHILD", "1")
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "isolated cancellation failed: {status}");
            break;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("persistent cancellation was retried instead of returned");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
