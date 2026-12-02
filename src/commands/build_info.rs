//! Compile-time identity for binding laboratory receipts to a binary.

use anyhow::{Result, ensure};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct BuildInfo {
    package: &'static str,
    version: &'static str,
    commit: Option<&'static str>,
    dirty: Option<bool>,
}

/// Values come from the compiler environment, never the running process.
pub fn report() -> Result<BuildInfo> {
    let commit = option_env!("IBCMD_BUILD_COMMIT");
    if let Some(commit) = commit {
        ensure!(
            commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "compiled IBCMD_BUILD_COMMIT is not a full Git commit"
        );
    }
    let dirty = match option_env!("IBCMD_BUILD_DIRTY") {
        None => None,
        Some("true") => Some(true),
        Some("false") => Some(false),
        Some(_) => anyhow::bail!("compiled IBCMD_BUILD_DIRTY is not true or false"),
    };
    Ok(BuildInfo {
        package: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        commit,
        dirty,
    })
}
