use std::fs;
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

use anyhow::{Result, bail};

pub(super) fn ordinary(path: &Path) -> Result<()> {
    if !path.is_absolute() {
        bail!("managed canonical absolute path required");
    }
    for ancestor in path.ancestors() {
        let metadata = fs::symlink_metadata(ancestor)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                bail!("managed reparse ancestry refused");
            }
        }
        if metadata.file_type().is_symlink() {
            bail!("managed symlink ancestry refused");
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn system_directory() -> Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buffer = [0u16; 32768];
    let length = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if length == 0 || length >= buffer.len() {
        bail!("OS SystemDirectory unproved");
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length]));
    ordinary(&path)?;
    Ok(path)
}
