//! Read-only descriptor-bound snapshot inspection for a disposable laboratory base.
use ibcmd_config_apply::snapshot::file;
use ibcmd_filedb::open_for_write;

fn main() -> anyhow::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("expected a disposable infobase path"))?;
    let mut session = open_for_write(std::path::Path::new(&path))?;
    let snapshot = file::read(&mut session)?;
    let fingerprint = snapshot
        .configuration
        .fingerprint()?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    println!(
        "{}",
        serde_json::json!({"active_rows":snapshot.configuration.active.len(),"staged_rows":snapshot.configuration.staged.len(),"params_rows":snapshot.configuration.params.len(),"files_rows":snapshot.configuration.files.len(),"schema_rows":snapshot.configuration.schema_storage.len(),"source_identity":snapshot.source_identity(),"configuration_fingerprint":fingerprint})
    );
    Ok(())
}
