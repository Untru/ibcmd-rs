use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail};
use uuid::Uuid;

#[derive(Debug)]
pub(super) struct UnclassifiedNilConnection;

impl std::fmt::Display for UnclassifiedNilConnection {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("managed connection inventory contains an unclassified nil infobase")
    }
}

impl std::error::Error for UnclassifiedNilConnection {}

pub(super) fn record_loaded(
    loaded: &mut BTreeSet<Uuid>,
    sessions: &[BTreeMap<String, String>],
    connections: &[BTreeMap<String, String>],
    owns_worker: impl Fn(Uuid) -> bool,
) -> Result<()> {
    for row in sessions {
        let infobase = infobase_id(row)?;
        if infobase.is_nil() {
            bail!("managed session inventory contains a nil infobase");
        }
        loaded.insert(infobase);
    }
    for row in connections {
        let infobase = infobase_id(row)?;
        if !infobase.is_nil() {
            loaded.insert(infobase);
            continue;
        }

        // 8.3.27.2342 reports these RAC and agent control connections with
        // no infobase, session number, or connection number. Their process
        // must already have been bound to this lifetime by RAC and OS census.
        let application = field(row, "application");
        let connection_number = field(row, "conn-id");
        let session_number = field(row, "session-number");
        if !matches!(application, Some("\"AgentStandardCall\"" | "\"RAS\""))
            || !is_canonical_zero(connection_number)
            || !is_canonical_zero(session_number)
        {
            return Err(UnclassifiedNilConnection.into());
        }
        let connection = Uuid::parse_str(
            field(row, "connection").context("management connection UUID missing")?,
        )?;
        if connection.is_nil() {
            bail!("managed nil-infobase connection has no connection identity");
        }
        let worker =
            Uuid::parse_str(field(row, "process").context("management process UUID missing")?)?;
        if worker.is_nil() || !owns_worker(worker) {
            bail!("managed nil-infobase connection is outside the owned worker inventory");
        }
    }
    Ok(())
}

fn is_canonical_zero(value: Option<&str>) -> bool {
    value.is_some_and(|text| text.len() == 1 && text.parse::<u32>() == Ok(0))
}

fn infobase_id(row: &BTreeMap<String, String>) -> Result<Uuid> {
    Ok(Uuid::parse_str(
        field(row, "infobase").context("loaded inventory UUID missing")?,
    )?)
}

fn field<'a>(row: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    row.get(key).map(String::as_str)
}

#[cfg(test)]
mod tests;
