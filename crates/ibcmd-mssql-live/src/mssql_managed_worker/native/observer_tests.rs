use super::*;

#[test]
fn only_distinct_complete_marker_rows_after_the_phase_boundary_count() {
    let first = b"\xEF\xBB\xBF02.12.2026 0:11:41 OK sentinel=1\r\n";
    let stale_tail = b"02.12.2026 0:11:42 OK sentinel=2";
    let floor = [first.as_slice(), stale_tail].concat();
    let delta = b"\r\n02.12.2026 0:11:43 OK sentinel=2\r\n02.12.2026 0:11:43 OK sentinel=2\r\n2026-12-02 00:11:44 OK sentinel=2\r\n2026-12-02 00:11:45 OK sentinel=2";
    let bytes = [floor.as_slice(), delta].concat();
    assert_eq!(verified_polls(b"", first, b'1').unwrap(), 1);
    assert_eq!(verified_polls(&floor, &bytes, b'2').unwrap(), 2);
    assert!(verified_polls(&floor, first, b'2').is_err());
    assert_eq!(
        verified_polls(b"", b"bad timestamp OK sentinel=2\n", b'2').unwrap(),
        0
    );
}

#[test]
fn sole_authenticated_thin_session_requires_target_owned_connection() {
    let infobase = Uuid::from_u128(1);
    let worker = Uuid::from_u128(2);
    let session = Uuid::from_u128(3);
    let connection = Uuid::from_u128(4);
    let sessions = blocks(&format!(
        "session: {session}\ninfobase: {infobase}\nprocess: {}\napp-id: 1CV8C\nuser-name: Reader\ncalls-all: 54\n",
        Uuid::nil()
    )).unwrap();
    let mut connections = blocks(&format!(
        "connection: {connection}\ninfobase: {infobase}\nprocess: {worker}\napplication: \"1CV8C\"\n"
    )).unwrap();
    assert_eq!(
        thin_session(&sessions, &connections, infobase, worker, "Reader").unwrap(),
        Some((session, 54))
    );
    assert_eq!(
        thin_session(&sessions, &[], infobase, worker, "Reader").unwrap(),
        None
    );
    assert!(
        thin_session(
            &[sessions[0].clone(), sessions[0].clone()],
            &connections,
            infobase,
            worker,
            "Reader"
        )
        .is_err()
    );
    assert!(thin_session(&sessions, &connections, infobase, worker, "Other").is_err());
    connections[0].insert("process".into(), Uuid::nil().to_string());
    assert!(thin_session(&sessions, &connections, infobase, worker, "Reader").is_err());
}
