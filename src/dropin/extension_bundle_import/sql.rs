//! SQL held staging is admitted only after its physical writer proof.
use super::*;

pub(super) fn stage_postgres(
    _target: &crate::sql::postgres::PgTarget,
    _input: &mut Input,
    _temporary: Option<&Path>,
) -> Result<StagePlan> {
    anyhow::bail!("PostgreSQL existing extension stage executor is not yet admitted")
}

pub(super) fn stage_mssql(
    _common: &Common,
    _config: &ConnectionConfig,
    _input: &mut Input,
    _temporary: Option<&Path>,
) -> Result<StagePlan> {
    anyhow::bail!("MSSQL existing extension stage executor is not yet admitted")
}
