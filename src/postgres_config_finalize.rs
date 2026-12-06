//! Explicitly finish the lifecycle of a verified resident recovery generation.
use crate::postgres_config_recover::{PostgresConfigRecoverArgs, client};
use anyhow::Result;

pub fn run(args: &PostgresConfigRecoverArgs) -> Result<()> {
    ibcmd_config_apply::postgres_apply::finalize(&client(args)?, &args.artifact)?;
    println!(
        "{{\"operation\":\"postgres-config-finalize\",\"finalized\":true,\"exact_recovery_available\":false}}"
    );
    Ok(())
}
