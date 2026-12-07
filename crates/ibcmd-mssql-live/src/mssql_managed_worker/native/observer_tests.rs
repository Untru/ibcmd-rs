use super::*;

#[test]
fn only_distinct_complete_marker_rows_after_the_phase_boundary_count() {
    let first = b"\xEF\xBB\xBF02.12.2026 0:11:41 OK sentinel=1\r\n";
    let stale_tail = b"02.12.2026 0:11:42 OK sentinel=2";
    let floor = [first.as_slice(), stale_tail].concat();
    let delta = b"\r\n02.12.2026 0:11:43 OK sentinel=2\r\n02.12.2026 0:11:44 HANDOFF OK sentinel=2\r\n02.12.2026 0:11:44 HANDOFF OK sentinel=2\r\n2026-12-02 00:11:45 HANDOFF OK sentinel=2\r\n2026-12-02 00:11:46 HANDOFF OK sentinel=2";
    let bytes = [floor.as_slice(), delta].concat();
    assert_eq!(verified_polls(b"", first, b'1', false).unwrap(), 1);
    assert_eq!(verified_polls(&floor, &bytes, b'2', true).unwrap(), 2);
    assert!(verified_polls(&floor, first, b'2', true).is_err());
    assert_eq!(
        verified_polls(b"", b"bad timestamp OK sentinel=2\n", b'2', false).unwrap(),
        0
    );
}

#[test]
fn original_client_rejects_mixed_and_new_generation_reads_even_before_handoff() {
    let old = b"2026-12-05 09:00:00 OK sentinel=1\r\n";
    assert!(require_retained_generation(old).is_ok());
    for wrong in [
        b"2026-12-05 09:00:01 ERR Mixed markers AAAAAB\r\n".as_slice(),
        b"2026-12-05 09:00:01 ERR platform call failed\r\n".as_slice(),
        b"2026-12-05 09:00:01 OK sentinel=2\r\n".as_slice(),
        b"2026-12-05 09:00:01 HANDOFF OK sentinel=2\r\n".as_slice(),
    ] {
        let bytes = [old.as_slice(), wrong, old].concat();
        assert!(require_retained_generation(&bytes).is_err());
    }
}

#[test]
fn sole_authenticated_thin_session_requires_target_owned_connection() {
    let infobase = Uuid::from_u128(1);
    let worker = Uuid::from_u128(2);
    let session = Uuid::from_u128(3);
    let connection = Uuid::from_u128(4);
    let mut sessions = blocks(&format!(
        "session: {session}\ninfobase: {infobase}\nprocess: {}\napp-id: 1CV8C\nuser-name: Reader\ncalls-all: 54\n",
        Uuid::nil()
    )).unwrap();
    let mut connections = blocks(&format!(
        "connection: {connection}\ninfobase: {infobase}\nprocess: {worker}\napplication: \"1CV8C\"\n"
    )).unwrap();
    assert_eq!(
        thin_session(&sessions, &connections, infobase, worker, None, "Reader").unwrap(),
        Some((session, 54))
    );
    assert_eq!(
        thin_session(&sessions, &[], infobase, worker, None, "Reader").unwrap(),
        None
    );
    assert!(
        thin_session(
            &[sessions[0].clone(), sessions[0].clone()],
            &connections,
            infobase,
            worker,
            None,
            "Reader"
        )
        .is_err()
    );
    assert!(thin_session(&sessions, &connections, infobase, worker, None, "Other").is_err());
    let retiring = Uuid::from_u128(5);
    sessions[0].insert("process".into(), retiring.to_string());
    assert_eq!(
        thin_session(
            &sessions,
            &connections,
            infobase,
            worker,
            Some(retiring),
            "Reader"
        )
        .unwrap(),
        None
    );
    sessions[0].insert("process".into(), worker.to_string());
    connections[0].insert("process".into(), retiring.to_string());
    assert_eq!(
        thin_session(
            &sessions,
            &connections,
            infobase,
            worker,
            Some(retiring),
            "Reader"
        )
        .unwrap(),
        None
    );
    assert!(thin_session(&sessions, &connections, infobase, worker, None, "Reader").is_err());
    connections[0].insert("process".into(), worker.to_string());
    assert_eq!(
        thin_session(
            &sessions,
            &connections,
            infobase,
            worker,
            Some(retiring),
            "Reader"
        )
        .unwrap(),
        Some((session, 54))
    );
    connections[0].insert("process".into(), Uuid::nil().to_string());
    assert!(
        thin_session(
            &sessions,
            &connections,
            infobase,
            worker,
            Some(retiring),
            "Reader"
        )
        .is_err()
    );
}

#[cfg(windows)]
#[test]
fn metadata_pin_tolerates_exclusive_native_style_append() {
    use std::io::Write;
    use std::os::windows::fs::OpenOptionsExt;

    let log = crate::test_scratch::TestScratch::adopt(
        std::env::temp_dir().join(format!("ibcmd-worker-observer-{}.log", Uuid::new_v4())),
    );
    fs::write(&log, b"before\n").unwrap();
    let mut observer = ThinObserver {
        log: log.to_path_buf(),
        previous_log: Vec::new(),
        retained_log: None,
        before: None,
    };
    assert_eq!(observer.read_log().unwrap().unwrap(), b"before\n");
    let mut exclusive_writer = fs::OpenOptions::new()
        .append(true)
        .share_mode(0)
        .open(&log)
        .unwrap();
    exclusive_writer.write_all(b"after\n").unwrap();
    assert!(observer.read_log().unwrap().is_none());
    drop(exclusive_writer);
    assert_eq!(observer.read_log().unwrap().unwrap(), b"before\nafter\n");
}
