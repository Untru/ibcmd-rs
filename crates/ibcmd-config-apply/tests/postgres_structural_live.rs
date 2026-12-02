//! Opt-in evidence on an owned applied source with a complete synthetic S1 stage.
use anyhow::{Result, ensure};
use ibcmd_config_apply::{
    postgres_apply::{self, Options},
    snapshot::postgres::read,
};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::postgres::{PgClient, PgTarget};

#[test]
#[ignore = "requires an explicitly selected disposable empty-table S1 PostgreSQL stage"]
fn unconsumed_structural_stage_is_refused_without_any_publication() -> Result<()> {
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let client = PgClient::new(target);
    let source = client.with_session(read)?;
    ensure!(!source.validate()?.is_first_application() && !source.staged.is_empty());
    let before = source.fingerprint()?;
    let profile = if std::env::var("IBCMD_RS_PG_TEST_PROFILE")? == "83" {
        BootstrapProfile::Platform83
    } else {
        BootstrapProfile::Platform85
    };
    let options = Options {
        bootstrap: BootstrapOptions {
            profile,
            ..Default::default()
        },
        recovery_root: std::env::var_os("IBCMD_RS_PG_TEST_RECOVERY")
            .unwrap()
            .into(),
        rehearse: false,
    };
    let refused = postgres_apply::apply(&client, &options).unwrap_err();
    ensure!(
        format!("{refused:#}")
            .contains("backend has not consumed the complete structural publication plan")
    );
    ensure!(client.with_session(read)?.fingerprint()? == before);
    Ok(())
}
