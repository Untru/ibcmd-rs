use super::*;
use crate::mssql_managed_worker::native::blocks;

// Authenticated RAC connection rows from the 2342 ordinary wide control.
const CONNECTIONS_2342: &str = r#"
connection     : 9a6b8617-ba3b-4c53-9748-4afdbce0266a
conn-id        : 0
host           : DESKTOP-F3N3LUG
process        : c3d134ed-2583-4253-823c-1969f9f8b154
infobase       : 00000000-0000-0000-0000-000000000000
application    : "AgentStandardCall"
connected-at   : 2026-12-02T00:04:37
session-number : 0
blocked-by-ls  : 0

connection     : c455d5ca-104f-4b15-96da-91edb46174ea
conn-id        : 0
host           : DESKTOP-F3N3LUG
process        : c3d134ed-2583-4253-823c-1969f9f8b154
infobase       : 00000000-0000-0000-0000-000000000000
application    : "RAS"
connected-at   : 2026-12-02T00:05:03
session-number : 0
blocked-by-ls  : 0

connection     : 265c5a65-131f-4668-af3c-12c907ef4249
conn-id        : 2
host           : DESKTOP-F3N3LUG
process        : c3d134ed-2583-4253-823c-1969f9f8b154
infobase       : f6247db4-df67-4f17-a7c0-a4cdae0a3ee9
application    : "1CV8C"
connected-at   : 2026-12-02T00:05:12
session-number : 0
blocked-by-ls  : 0
"#;
const WORKER: Uuid = uuid::uuid!("c3d134ed-2583-4253-823c-1969f9f8b154");
const TARGET: Uuid = uuid::uuid!("f6247db4-df67-4f17-a7c0-a4cdae0a3ee9");
const PROFILE: MssqlNativePlatformProfile = MssqlNativePlatformProfile::Platform8_3_27_2342;

#[test]
fn measured_management_rows_do_not_hide_nonnil_loads() -> Result<()> {
    let mut connections = blocks(CONNECTIONS_2342)?;
    let mut loaded = BTreeSet::new();
    record_loaded(&mut loaded, &[], &connections, PROFILE, |id| id == WORKER)?;
    assert_eq!(loaded, BTreeSet::from([TARGET]));

    let replacement = Uuid::from_u128(42);
    connections[1].insert("process".into(), replacement.to_string());
    let foreign = Uuid::from_u128(43);
    let mut attributed_management = connections[0].clone();
    attributed_management.insert("infobase".into(), foreign.to_string());
    connections.push(attributed_management);
    let sessions = blocks(
        "infobase : f6247db4-df67-4f17-a7c0-a4cdae0a3ee9\nprocess : 00000000-0000-0000-0000-000000000000",
    )?;
    loaded.clear();
    record_loaded(&mut loaded, &sessions, &connections, PROFILE, |id| {
        id == WORKER || id == replacement
    })?;
    assert_eq!(loaded, BTreeSet::from([TARGET, foreign]));
    Ok(())
}

#[test]
fn nil_without_exact_management_attribution_refuses() -> Result<()> {
    let rows = blocks(CONNECTIONS_2342)?;
    let owns = |id| id == WORKER;
    for (field, value) in [
        ("application", Some("\"1CV8C\"")),
        ("application", Some("\"ras\"")),
        ("conn-id", Some("1")),
        ("conn-id", Some("00")),
        ("conn-id", Some("+0")),
        ("session-number", Some("1")),
        ("session-number", None),
        ("connection", None),
        ("connection", Some("00000000-0000-0000-0000-000000000000")),
        ("process", None),
        ("process", Some("00000000-0000-0000-0000-000000000000")),
        ("process", Some("1a9f6530-829e-46ae-82e5-66c13395e09c")),
    ] {
        let mut row = rows[1].clone();
        if let Some(value) = value {
            row.insert(field.into(), value.into());
        } else {
            row.remove(field);
        }
        assert!(
            record_loaded(&mut BTreeSet::new(), &[], &[row], PROFILE, owns).is_err(),
            "{field}={value:?}"
        );
    }
    assert!(record_loaded(&mut BTreeSet::new(), &rows[0..1], &[], PROFILE, owns).is_err());
    assert!(record_loaded(&mut BTreeSet::new(), &[], &rows, PROFILE, |_| false).is_err());
    Ok(())
}

#[test]
fn scheduler_has_an_exact_profile_and_owned_worker() -> Result<()> {
    // Recorded while a 2342 thin client polled an isolated BSP infobase.
    let rows = blocks(
        r#"connection     : c996f18f-cba0-4b09-979a-53f64c4f8226
conn-id        : 0
process        : 5bae8e09-247e-4b78-a461-c36313a71784
infobase       : 00000000-0000-0000-0000-000000000000
application    : "JobScheduler"
session-number : 0"#,
    )?;
    let owns = |id| id == uuid::uuid!("5bae8e09-247e-4b78-a461-c36313a71784");
    let mut loaded = BTreeSet::new();
    record_loaded(&mut loaded, &[], &rows, PROFILE, owns)?;
    assert!(loaded.is_empty());
    assert!(record_loaded(&mut loaded, &[], &rows, PROFILE, |_| false).is_err());
    assert!(
        record_loaded(
            &mut loaded,
            &[],
            &rows,
            MssqlNativePlatformProfile::Platform8_3_27_2214,
            owns,
        )
        .is_err()
    );

    for (field, invalid) in [
        ("conn-id", "1"),
        ("session-number", "1"),
        ("application", "\"jobscheduler\""),
    ] {
        let mut row = rows[0].clone();
        row.insert(field.into(), invalid.into());
        assert!(record_loaded(&mut loaded, &[], &[row], PROFILE, owns).is_err());
    }
    Ok(())
}
