//! Read-only receipt of the existing source-bound Rights writer's plaintext.
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_blob::role_rights_writer::{
    SourceTreeRoleRightsSource, role_source_matches_export, write_role_rights,
};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn main() -> Result<()> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    ensure!(
        args.len() == 2 || args.len() == 3,
        "source-root Rights.xml-relative-path [canonical-exported-Rights.xml]"
    );
    let root = PathBuf::from(&args[0]);
    let path = root.join(&args[1]);
    let xml = std::fs::read(&path).context("read source Rights.xml")?;
    let source = SourceTreeRoleRightsSource::new(root);
    let written = write_role_rights(&xml, &source)?;
    println!("XML sha256 {:x}", Sha256::digest(&xml));
    println!("Plaintext sha256 {:x}", Sha256::digest(&written.plain));
    println!("Plaintext bytes {}", written.plain.len());
    if let Some(export) = args.get(2) {
        let bytes = std::fs::read(export)?;
        ensure!(
            role_source_matches_export(&xml, &bytes, &source),
            "typed read-back differs from expected source projection"
        );
        println!("Canonical export sha256 {:x}", Sha256::digest(&bytes));
        println!("Typed read-back accepted");
    }
    Ok(())
}
