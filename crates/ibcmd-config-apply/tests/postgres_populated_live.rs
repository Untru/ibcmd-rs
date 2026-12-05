//! Selected disposable native-derived clean-room widening stage; no platform
//! process is invoked by the candidate. Fixture provisioning is external.
use anyhow::{Result, ensure};
use ibcmd_config_apply::postgres_apply::{self, Options};
use ibcmd_restructure_engine::restructure::bootstrap::{BootstrapOptions, BootstrapProfile};
use ibcmd_sql::sql::{
    SqlParam,
    postgres::{PgClient, PgTarget, query_on},
};

#[derive(Debug, PartialEq, Eq)]
struct Record {
    id: Vec<u8>,
    code: String,
    description: String,
    sort: String,
    marked: i64,
    predefined: Vec<u8>,
    version: i64,
    xmin: String,
}

fn records(client: &PgClient) -> Result<Vec<Record>> {
    client.with_session(|c| {
        let mut records = Vec::new();
        query_on(c,"SELECT _idrref,_code::text,_description::text,_fld55::text,_marked,_predefinedid,_version,xmin::text FROM public._reference53 ORDER BY _code",&[],&mut |mut r| {
            records.push(Record { id:r.take_binary(0)?,code:r.take_text(1)?,description:r.take_text(2)?,sort:r.take_text(3)?,marked:r.i64(4)?,predefined:r.take_binary(5)?,version:r.i64(6)?,xmin:r.take_text(7)? });
            Ok(())
        })?;
        Ok(records)
    })
}

#[test]
#[ignore = "requires an explicitly selected disposable genuine S1 string-widening stage"]
fn populated_string_widening_preserves_records_with_native_version_policy() -> Result<()> {
    run_transition(Scenario::Widen)
}

#[test]
#[ignore = "requires an explicitly selected disposable genuine S1 added-string stage"]
fn populated_added_string_preserves_records_with_native_default_and_version() -> Result<()> {
    run_transition(Scenario::StringDefault)
}

#[test]
#[ignore = "requires an explicitly selected genuine Date/Boolean/Numeric/Reference default stage"]
fn populated_scalar_defaults_follow_measured_native_policy() -> Result<()> {
    run_transition(Scenario::ScalarDefaults)
}

#[test]
#[ignore = "requires the genuine four-default cohort; remains red until shared S1 reference mapping exists"]
fn populated_reference_default_follows_measured_native_policy() -> Result<()> {
    run_transition(Scenario::ReferenceDefaults)
}

#[derive(Clone, Copy)]
enum Scenario {
    Widen,
    StringDefault,
    ScalarDefaults,
    ReferenceDefaults,
}

fn run_transition(scenario: Scenario) -> Result<()> {
    let widen = matches!(scenario, Scenario::Widen);
    let target = PgTarget::new(
        &std::env::var("IBCMD_RS_PG_TEST_SERVER")?,
        &std::env::var("IBCMD_RS_PG_TEST_DATABASE")?,
        Some(&std::env::var("IBCMD_RS_PG_TEST_USER")?),
        None,
    )?;
    let client = PgClient::new(target);
    let profile = match std::env::var("IBCMD_RS_PG_TEST_PROFILE")?.as_str() {
        "83" => BootstrapProfile::Platform83,
        "85" => BootstrapProfile::Platform85,
        _ => anyhow::bail!("explicit 83/85 source profile required"),
    };
    seed(&client)?;
    let mut before = records(&client)?;
    let original = records(&client)?;
    let source =
        client.with_session(|c| ibcmd_config_apply::snapshot::postgres::read(c)?.fingerprint())?;
    let original_identity = identity(&client)?;
    ensure!(before.len() == 2 && before[1].version == 17);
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
    let report = postgres_apply::apply(&client, &options)?;
    ensure!(report.executed && report.rebuilt_tables > 0);
    let after = records(&client)?;
    ensure!(after.len() == before.len());
    for (before, after) in before.iter_mut().zip(&after) {
        // Native27/85 NG-copy oracle omits the version column: integer zero
        // and a newly inserted MVCC row, never an invented MSSQL rowversion.
        ensure!(after.version == 0 && after.xmin != before.xmin);
        before.version = after.version;
        before.xmin.clone_from(&after.xmin);
        ensure!(
            *before == *after,
            "populated widening changed a mapped value"
        );
    }
    client.with_session(|c| {
        let mut ty = Vec::new();
        query_on(c,"SELECT format_type(atttypid,atttypmod) FROM pg_attribute WHERE attrelid='public._reference53'::regclass AND attname='_fld55'",&[],&mut |mut row| {ty.push(row.take_text(0)?);Ok(())})?;
        ensure!(ty == [if widen { "mvarchar(40)" } else { "mvarchar(20)" }]);
        if matches!(scenario,Scenario::StringDefault) {
            let mut added=Vec::new();
            query_on(c,"SELECT _fld60::text FROM public._reference53 ORDER BY _code",&[],&mut |mut row| {added.push(row.take_text(0)?);Ok(())})?;
            ensure!(added==["",""]);
        }
        if matches!(scenario,Scenario::ScalarDefaults|Scenario::ReferenceDefaults) {
            let mut added=Vec::new();
            query_on(c,"SELECT _fld60::text,_fld61,_fld62::text FROM public._reference53 ORDER BY _code",&[],&mut |mut row| {
                added.push((row.take_text(0)?,row.i64(1)?,row.take_text(2)?));Ok(())
            })?;
            ensure!(added.len()==2 && added.iter().all(|(date,boolean,number)|date=="0001-01-01 00:00:00" && *boolean==0 && number=="0.000"),"typed defaults differ from measured native PG values");
        }
        if matches!(scenario,Scenario::ReferenceDefaults) {
            let mut references=Vec::new();query_on(c,"SELECT _fld63rref FROM public._reference53 ORDER BY _code",&[],&mut |mut row|{references.push(row.take_binary(0)?);Ok(())})?;
            ensure!(references==[vec![0;16],vec![0;16]],"reference default differs from native PG");
        }
        Ok(())
    })?;
    ensure!(postgres_apply::apply(&client, &options)?.nothing_to_apply);
    let artifact = report.recovery_dir.as_ref().unwrap();
    postgres_apply::recover(&client, artifact)?;
    ensure!(
        records(&client)? == original,
        "recovery changed original values or xmin"
    );
    ensure!(
        identity(&client)? == original_identity,
        "recovery changed original OIDs, ctid or type namespaces"
    );
    ensure!(
        client.with_session(|c| ibcmd_config_apply::snapshot::postgres::read(c)?.fingerprint())?
            == source,
        "recovery changed complete source"
    );
    let accepted = postgres_apply::apply(&client, &options)?;
    let accepted_records = records(&client)?;
    postgres_apply::finalize(&client, accepted.recovery_dir.as_ref().unwrap())?;
    ensure!(
        records(&client)? == accepted_records,
        "finalization changed public data/version"
    );
    ensure!(
        postgres_apply::recover(&client, accepted.recovery_dir.as_ref().unwrap()).is_err(),
        "finalized originals must not be recreated from pack data"
    );
    Ok(())
}

fn identity(client: &PgClient) -> Result<Vec<String>> {
    client.with_session(|c| {
        let mut values=Vec::new();
        query_on(c,"SELECT json_build_object('oid',c.oid::bigint,'filenode',c.relfilenode::bigint,'row',r.oid::bigint,'rowname',r.typname,'rownamespace',r.typnamespace::bigint,'array',a.oid::bigint,'arrayname',a.typname,'arraynamespace',a.typnamespace::bigint,'records',(SELECT json_agg(json_build_object('ctid',t.ctid::text,'xmin',t.xmin::text,'data',row_to_json(t)) ORDER BY _code) FROM public._reference53 t))::text FROM pg_class c JOIN pg_type r ON r.oid=c.reltype JOIN pg_type a ON a.oid=r.typarray WHERE c.oid='public._reference53'::regclass",&[],&mut |mut r|{values.push(r.take_text(0)?);Ok(())})?;
        ensure!(values.len()==1); Ok(values)
    })
}

fn records_count(c: &mut ibcmd_sql::sql::postgres::PgConnection) -> Result<i64> {
    let mut counts = Vec::new();
    query_on(
        c,
        "SELECT count(*) FROM public._reference53",
        &[],
        &mut |r| {
            counts.push(r.i64(0)?);
            Ok(())
        },
    )?;
    ensure!(counts.len() == 1);
    Ok(counts[0])
}

fn seed(client: &PgClient) -> Result<()> {
    client.with_session(|c| {
        ensure!(records_count(c)? == 0, "fresh empty application fixture required");
        let zero = [0; 16];
        for (number, version, sort) in [(1u8, 0, "Alpha Рус 😀"), (2u8, 17, "Beta")] {
            let mut id = [0; 16];
            id[15] = number;
            let code = format!("{number:09}");
            query_on(c,"INSERT INTO public._reference53(_idrref,_version,_marked,_predefinedid,_code,_description,_fld55) VALUES($1,$2,false,$3,$4::public.mvarchar(9),$5::public.mvarchar(25),$6::public.mvarchar(20))",&[
                SqlParam::Binary(&id),SqlParam::I32(version),SqlParam::Binary(&zero),SqlParam::Text(&code),SqlParam::Text("Owned candidate valid SQL seed"),SqlParam::Text(sort),
            ],&mut |_|Ok(()))?;
        }
        Ok(())
    })?;
    Ok(())
}

#[path = "support/postgres_populated_negative.rs"]
mod negative;

#[path = "support/postgres_populated_successor.rs"]
mod successor;
