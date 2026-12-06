//! A first-generation repair must independently prove its pending declaration.

use anyhow::Result;
use ibcmd_restructure_engine::restructure::bootstrap::BootstrapOptions;

use crate::{portable::PublicationPlan, snapshot::{ConfigurationSnapshot, StoredTimestamp}};

fn prepare(raw: &ConfigurationSnapshot, _options: &BootstrapOptions, _clock: &StoredTimestamp) -> Result<PublicationPlan> {
    crate::config_repair::require_settled_sql(raw)?;
    anyhow::bail!("no SQL interruption admission")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mssql_config_apply::first_route_tests::repair_stage, portable::plan_first, snapshot::StoredRow};
    use ibcmd_restructure::{names::{deflate, version_row}, schema::DbSchema, service_cache::{DB_NAMES, DB_NAMES_VERSION, MOBILE_VERSIONS, PROSPECTIVE_SERVICE_SUFFIX}};
    use ibcmd_restructure_engine::restructure::{bootstrap::BootstrapProfile, storage};
    use uuid::Uuid;

    fn row(name: &str, bytes: Vec<u8>, clock: &StoredTimestamp) -> StoredRow {
        StoredRow { name: name.into(), part: 0, creation: clock.clone(), modified: clock.clone(), attributes: 0, data_size: bytes.len() as u64, bytes }
    }

    fn interrupted(profile: BootstrapProfile) -> (ConfigurationSnapshot, BootstrapOptions, StoredTimestamp) {
        let mut source = repair_stage(profile == BootstrapProfile::Platform85);
        let clock = StoredTimestamp::PostgreSql("2026-12-01T22:30:00.000000 AD".into());
        for record in source.staged.iter_mut().chain(&mut source.params).chain(&mut source.files) {
            record.creation = clock.clone();
            record.modified = clock.clone();
        }
        let schema = include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBSchema.txt").to_vec();
        let names = include_bytes!("../../../../docs/apply/evidence/native-create-8.3.27/DBNames.txt");
        source.published_schema = schema.clone();
        source.schema_storage[0].current_schema = schema.clone();
        source.params.retain(|item| item.name != DB_NAMES);
        source.params.push(row(DB_NAMES, deflate(names).unwrap(), &clock));
        source.params.push(row(DB_NAMES_VERSION, version_row(&Uuid::new_v4().to_string()), &clock));
        let options = BootstrapOptions { profile, ..Default::default() };
        let plan = plan_first(&source, &options, &clock).unwrap();
        assert!(plan.initial_rows().is_empty());
        assert!(!plan.created_tables().is_empty());
        let old = DbSchema::parse_strict(&schema).unwrap();
        let final_schema = DbSchema::parse_strict(&plan.output().published_schema).unwrap();
        let pending = DbSchema::from_tables((0..final_schema.len()).filter(|&i| old.position(final_schema.view(i).unwrap().name()).is_none()).map(|i| final_schema.tables()[i].clone()).collect());
        assert!(!pending.is_empty());
        source.schema_storage[0].status = storage::STATUS_CREATED;
        source.schema_storage[0].new_generation_created = pending.to_text();
        source.active = source.staged.iter().cloned().map(|mut row| { row.name.push_str(".new"); row }).collect();
        source.files.push(row(&format!("{MOBILE_VERSIONS}{PROSPECTIVE_SERVICE_SUFFIX}"), format!("{{1,{}}}", Uuid::new_v4()).into_bytes(), &clock));
        (source, options, clock)
    }

    #[test]
    fn prepared_empty_sql_generation_matches_exact_first_stage_on_both_profiles() {
        for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
            let (source, options, clock) = interrupted(profile);
            let plan = prepare(&source, &options, &clock).unwrap();
            assert!(!plan.created_tables().is_empty());
            assert!(plan.initial_rows().is_empty());
        }
    }
}
