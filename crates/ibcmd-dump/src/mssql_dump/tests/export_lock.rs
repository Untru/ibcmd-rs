use super::super::export_lock::{ExportLocks, Outcome, WARNING, classify};
use crate::test_scratch::TestScratch;
use anyhow::Result;
use std::path::Path;
use std::{fs, io};

#[cfg(unix)]
const UNSUPPORTED: &[i32] = &[
    libc::EBADF,
    libc::ENOLCK,
    libc::EOPNOTSUPP,
    libc::ENOTSUP,
    libc::ENOSYS,
    libc::EINVAL,
];
#[cfg(unix)]
const HELD: &[i32] = &[libc::EAGAIN, libc::EWOULDBLOCK];
#[cfg(unix)]
const FATAL: &[i32] = &[libc::EACCES, libc::EPERM, libc::ENOENT, libc::EIO];

#[cfg(windows)]
use windows_sys::Win32::Foundation::*;
#[cfg(windows)]
const UNSUPPORTED: &[i32] = &[
    ERROR_NOT_SUPPORTED as i32,
    ERROR_INVALID_FUNCTION as i32,
    ERROR_CALL_NOT_IMPLEMENTED as i32,
];
#[cfg(windows)]
const HELD: &[i32] = &[
    ERROR_ALREADY_EXISTS as i32,
    ERROR_LOCK_VIOLATION as i32,
    ERROR_SHARING_VIOLATION as i32,
];
#[cfg(windows)]
const FATAL: &[i32] = &[
    ERROR_ACCESS_DENIED as i32,
    ERROR_PATH_NOT_FOUND as i32,
    ERROR_INVALID_PARAMETER as i32,
];

#[test]
fn only_known_lock_errors_allow_an_unlocked_export() {
    for &code in UNSUPPORTED {
        assert!(matches!(
            classify(io::Error::from_raw_os_error(code)),
            Ok(Outcome::Unsupported)
        ));
    }
    for &code in HELD {
        assert!(matches!(
            classify(io::Error::from_raw_os_error(code)),
            Ok(Outcome::Held)
        ));
    }
    for &code in FATAL {
        assert_eq!(
            classify(io::Error::from_raw_os_error(code))
                .err()
                .unwrap()
                .raw_os_error(),
            Some(code)
        );
    }
    assert!(classify(io::Error::other("unknown")).is_err());
}

#[test]
fn unsupported_lock_allows_publication_but_never_masks_contention() -> Result<()> {
    let root = TestScratch::new("export-lock");
    let locks = ExportLocks::default();
    let unsupported = |_: &Path| classify(io::Error::from_raw_os_error(UNSUPPORTED[0]));
    let lock = locks.acquire_with(&root, unsupported)?;
    assert_eq!(lock.warnings(), [WARNING]);
    lock.check(&root)?;
    // Overwrite also needs an exclusive rename primitive on these platforms.
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    {
        let stage = crate::overwrite::Overwrite::prepare_with_lock(&root, lock)?;
        fs::write(stage.tree().join("new"), b"published")?;
        stage.publish()?;
        assert_eq!(fs::read(root.join("new"))?, b"published");
    }

    let child = root.join("child");
    fs::create_dir(&child)?;
    let child_lock = locks.acquire_with(&child, unsupported)?;
    assert!(child_lock.check(&root).is_err());
    assert_eq!(locks.warnings(), [WARNING]);
    let error = locks
        .acquire_with(&child, |_| classify(io::Error::from_raw_os_error(HELD[0])))
        .err()
        .unwrap();
    assert!(
        error
            .to_string()
            .contains("another export is already running")
    );
    // An open error with the same errno must not trigger the fallback.
    let open_error = io::Error::from_raw_os_error(UNSUPPORTED[0]);
    assert!(locks.acquire_with(&child, |_| Err(open_error)).is_err());
    assert!(locks.acquire(&root.join("missing")).is_err());
    Ok(())
}
