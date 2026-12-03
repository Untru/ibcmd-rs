//! Compare the stable configuration/service postimage of a live first apply.
use anyhow::{Result, ensure};
use ibcmd_config_apply::snapshot::{ConfigurationSnapshot, StoredRow};
use std::collections::{BTreeMap, BTreeSet};

fn content(rows: &[StoredRow], include: impl Fn(&str) -> bool) -> BTreeMap<(String, u32), Vec<u8>> {
    rows.iter()
        .filter(|row| include(&row.name))
        .map(|row| ((row.name.to_ascii_lowercase(), row.part), row.bytes.clone()))
        .collect()
}

pub fn check(expected: &ConfigurationSnapshot, actual: &ConfigurationSnapshot) -> Result<()> {
    ensure!(
        actual.published_schema == expected.published_schema,
        "published schema differs from native-parity planner"
    );
    ensure!(
        content(&expected.active, |_| true) == content(&actual.active, |_| true),
        "active CONFIG content differs"
    );
    ensure!(
        actual.staged.is_empty(),
        "staging rows remain after publication"
    );
    let stable = |name: &str| name.ends_with(".si") || name.eq_ignore_ascii_case("DBNames");
    let expected_params = content(&expected.params, stable);
    ensure!(
        expected_params
            .keys()
            .filter(|(name, _)| name.ends_with(".si"))
            .map(|(name, _)| name)
            .collect::<BTreeSet<_>>()
            .len()
            == 16,
        "planner must publish all sixteen service caches"
    );
    ensure!(
        expected_params == content(&actual.params, stable),
        "DBNames or service cache content differs"
    );
    Ok(())
}
