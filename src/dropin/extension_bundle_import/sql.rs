//! SQL held staging is admitted only after its physical writer proof.
use super::*;

pub(super) fn stage_postgres(
    target: &crate::sql::postgres::PgTarget,
    input: &mut Input,
    temporary: Option<&Path>,
) -> Result<StagePlan> {
    super::postgres::stage(target, input, temporary)
}

pub(super) fn validate_clock(clock: &str, separator: u8) -> Result<()> {
    let bytes = clock.as_bytes();
    ensure!(
        bytes.len() == 19
            && bytes.iter().enumerate().all(|(i, b)| match i {
                4 | 7 => *b == b'-',
                10 => *b == separator,
                13 | 16 => *b == b':',
                _ => b.is_ascii_digit(),
            }),
        "unclassified SQL extension stage timestamp projection"
    );
    Ok(())
}

pub(super) fn stage_mssql(
    common: &Common,
    config: &ConnectionConfig,
    input: &mut Input,
    temporary: Option<&Path>,
) -> Result<StagePlan> {
    super::mssql::stage(common, config, input, temporary)
}
