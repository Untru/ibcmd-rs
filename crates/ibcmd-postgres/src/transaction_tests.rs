use super::*;
use std::io::Cursor;

struct Wire {
    input: Cursor<Vec<u8>>,
}

impl Read for Wire {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        self.input.read(bytes)
    }
}

impl Write for Wire {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn frame(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut result = vec![tag];
    result.extend_from_slice(&(4 + body.len() as u32).to_be_bytes());
    result.extend_from_slice(body);
    result
}

fn connection(messages: Vec<Vec<u8>>) -> PgConnection {
    PgConnection {
        stream: Some(BufReader::new(Box::new(Wire {
            input: Cursor::new(messages.concat()),
        }))),
        transaction_status: Some(TransactionStatus::Idle),
        open_transaction_marker: None,
    }
}

#[test]
fn lifecycle_marker_retains_normal_statements_and_failed_block_until_rollback() {
    let mut connection = connection(vec![
        frame(b'C', b"BEGIN\0"),
        frame(b'Z', b"T"),
        frame(b'C', b"SELECT 0\0"),
        frame(b'Z', b"T"),
        frame(b'C', b"UPDATE 1\0"),
        frame(b'Z', b"T"),
        frame(b'E', b"SERROR\0C22012\0Mdivision by zero\0\0"),
        frame(b'Z', b"E"),
        frame(b'C', b"ROLLBACK\0"),
        frame(b'Z', b"I"),
        frame(b'C', b"START TRANSACTION\0"),
        frame(b'Z', b"T"),
        frame(b'C', b"COMMIT\0"),
        frame(b'Z', b"I"),
    ]);
    assert_eq!(connection.transaction_marker(), None);
    connection.query("BEGIN", &mut |_| Ok(())).unwrap();
    let first = connection.transaction_marker().unwrap();
    connection
        .query("SELECT value FROM synthetic", &mut |_| Ok(()))
        .unwrap();
    assert_eq!(connection.transaction_marker(), Some(first));
    assert_eq!(
        connection
            .query_params("UPDATE synthetic SET value=1", &[], |_, _| Ok(()))
            .unwrap(),
        1
    );
    assert_eq!(connection.transaction_marker(), Some(first));
    assert!(connection.query("SELECT 1 / 0", &mut |_| Ok(())).is_err());
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::FailedTransaction)
    );
    assert_eq!(connection.transaction_marker(), Some(first));
    connection.query("ROLLBACK", &mut |_| Ok(())).unwrap();
    assert_eq!(connection.transaction_marker(), None);
    connection
        .query("START TRANSACTION", &mut |_| Ok(()))
        .unwrap();
    assert_ne!(connection.transaction_marker(), Some(first));
    connection.query("COMMIT", &mut |_| Ok(())).unwrap();
    assert_eq!(connection.transaction_marker(), None);
}

#[test]
fn every_lifecycle_receipt_changes_marker_even_when_ready_stays_active() {
    let mut session = connection(vec![
        frame(b'C', b"BEGIN\0"),
        frame(b'Z', b"T"),
        frame(b'C', b"COMMIT\0"),
        frame(b'Z', b"T"),
        frame(b'C', b"ROLLBACK\0"),
        frame(b'C', b"BEGIN\0"),
        frame(b'Z', b"T"),
        frame(b'C', b"SAVEPOINT\0"),
        frame(b'Z', b"T"),
        frame(b'C', b"ROLLBACK\0"),
        frame(b'Z', b"T"),
    ]);
    session.query("BEGIN", &mut |_| Ok(())).unwrap();
    let first = session.transaction_marker().unwrap();
    session
        .query_params("COMMIT AND CHAIN", &[], |_, _| Ok(()))
        .unwrap();
    let second = session.transaction_marker().unwrap();
    assert_ne!(first, second);
    session.query("ROLLBACK; BEGIN", &mut |_| Ok(())).unwrap();
    let third = session.transaction_marker().unwrap();
    assert_ne!(second, third);
    session
        .query("SAVEPOINT before_read", &mut |_| Ok(()))
        .unwrap();
    assert_eq!(session.transaction_marker(), Some(third));
    // PostgreSQL uses the same ROLLBACK tag for a savepoint rollback. The
    // generic query still succeeds, but an owned apply cannot certify the
    // ambiguous receipt as continued ownership.
    session
        .query("ROLLBACK TO SAVEPOINT before_read", &mut |_| Ok(()))
        .unwrap();
    let fourth = session.transaction_marker().unwrap();
    assert_ne!(third, fourth);
    assert_eq!(
        session.transaction_status(),
        Some(TransactionStatus::InTransaction)
    );

    let mut other_session = connection(vec![frame(b'C', b"BEGIN\0"), frame(b'Z', b"T")]);
    other_session.query("BEGIN", &mut |_| Ok(())).unwrap();
    assert_ne!(
        session.transaction_marker(),
        other_session.transaction_marker()
    );
    session.disconnect();
    assert_eq!(session.transaction_marker(), None);
}

#[test]
fn command_completion_distinguishes_failed_commit_from_commit() {
    let mut connection = connection(vec![
        frame(b'C', b"BEGIN\0"),
        frame(b'Z', b"T"),
        frame(b'E', b"SERROR\0C22012\0Mdivision by zero\0\0"),
        frame(b'Z', b"E"),
        frame(b'C', b"ROLLBACK\0"),
        frame(b'Z', b"I"),
        frame(b'C', b"BEGIN\0"),
        frame(b'Z', b"T"),
        frame(b'C', b"COMMIT\0"),
        frame(b'Z', b"I"),
    ]);
    connection.query("BEGIN", &mut |_| Ok(())).unwrap();
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::InTransaction)
    );
    assert!(connection.query("SELECT 1 / 0", &mut |_| Ok(())).is_err());
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::FailedTransaction)
    );
    assert_eq!(
        connection
            .query_with_tags("COMMIT", &mut |_| Ok(()))
            .unwrap(),
        ["ROLLBACK"]
    );
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::Idle)
    );
    connection.query("BEGIN", &mut |_| Ok(())).unwrap();
    assert_eq!(
        connection
            .query_with_tags("COMMIT", &mut |_| Ok(()))
            .unwrap(),
        ["COMMIT"]
    );
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::Idle)
    );
}

#[test]
fn a_drained_callback_error_keeps_the_authoritative_ready_status() {
    let mut connection = connection(vec![
        frame(b'D', b"\0\x01\0\0\0\x011"),
        frame(b'C', b"SELECT 1\0"),
        frame(b'Z', b"T"),
    ]);
    let error = connection
        .query("SELECT 1", &mut |_| bail!("cancelled row"))
        .unwrap_err();
    assert_eq!(error.to_string(), "cancelled row");
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::InTransaction)
    );
}

#[test]
fn undrained_messages_disconnect_and_invalid_ready_never_look_ready() {
    for messages in [
        vec![],
        vec![frame(b'D', b"invalid row")],
        vec![frame(b'C', b"unterminated")],
        vec![frame(b'Z', b"")],
        vec![frame(b'Z', b"II")],
        vec![frame(b'Z', b"X")],
    ] {
        let mut transcript = vec![frame(b'C', b"BEGIN\0"), frame(b'Z', b"T")];
        transcript.extend(messages);
        let mut connection = connection(transcript);
        connection.query("BEGIN", &mut |_| Ok(())).unwrap();
        assert!(connection.transaction_marker().is_some());
        assert!(connection.query("SELECT 1", &mut |_| Ok(())).is_err());
        assert_eq!(connection.transaction_status(), None);
        assert_eq!(connection.transaction_marker(), None);
        connection.disconnect();
        assert!(connection.stream.is_none());
        assert!(connection.query("ROLLBACK", &mut |_| Ok(())).is_err());
        assert_eq!(connection.transaction_status(), None);
    }
}

#[test]
fn extended_query_error_reports_failed_transaction_after_sync() {
    let mut connection = connection(vec![
        frame(b'E', b"SERROR\0C23505\0Mduplicate\0\0"),
        frame(b'Z', b"E"),
    ]);
    assert!(
        connection
            .query_params(
                "INSERT INTO x VALUES ($1)",
                &[(23, &1i32.to_be_bytes())],
                |_, _| Ok(())
            )
            .is_err()
    );
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::FailedTransaction)
    );
}

#[test]
fn extended_queries_retain_exact_completion_without_changing_affected_counts() {
    let mut connection = connection(vec![
        frame(b'C', b"SELECT 0\0"),
        frame(b'Z', b"T"),
        frame(b'I', b""),
        frame(b'Z', b"T"),
        frame(b'C', b"UPDATE 7\0"),
        frame(b'Z', b"T"),
    ]);
    assert_eq!(
        connection
            .query_params_with_tag("SELECT value FROM synthetic", &[], |_, _| Ok(()))
            .unwrap(),
        (0, Some("SELECT 0".to_owned()))
    );
    assert_eq!(
        connection
            .query_params_with_tag("", &[], |_, _| Ok(()))
            .unwrap(),
        (0, None)
    );
    assert_eq!(
        connection
            .query_params("UPDATE synthetic SET value=1", &[], |_, _| Ok(()))
            .unwrap(),
        7
    );
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::InTransaction)
    );
}

#[test]
fn invalid_extended_completion_cannot_leave_a_ready_session() {
    for messages in [
        vec![frame(b'C', b"SELECT 0")],
        vec![frame(b'C', b"SELECT 0\0"), frame(b'C', b"SELECT 0\0")],
        vec![frame(b'Z', b"T")],
    ] {
        let mut connection = connection(messages);
        assert!(
            connection
                .query_params_with_tag("SELECT value FROM synthetic", &[], |_, _| Ok(()))
                .is_err()
        );
        assert_eq!(connection.transaction_status(), None);
    }
}

#[test]
fn both_copy_protocols_consume_their_ready_transaction_state() {
    let mut connection = connection(vec![
        frame(b'C', b"BEGIN\0"),
        frame(b'Z', b"T"),
        frame(b'G', &[0, 0, 1, 0, 0]),
        frame(b'C', b"COPY 2\0"),
        frame(b'Z', b"T"),
        frame(b'G', &[1, 0, 1, 0, 1]),
        frame(b'E', b"SERROR\0C57014\0Mcopy cancelled\0\0"),
        frame(b'Z', b"E"),
    ]);
    connection.query("BEGIN", &mut |_| Ok(())).unwrap();
    let marker = connection.transaction_marker().unwrap();
    connection
        .copy_in(
            "COPY x FROM STDIN",
            [b"1\n".to_vec(), b"2\n".to_vec()].into_iter(),
        )
        .unwrap();
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::InTransaction)
    );
    assert_eq!(connection.transaction_marker(), Some(marker));
    let error = connection
        .copy_binary("COPY x FROM STDIN BINARY", |_| bail!("producer stopped"))
        .unwrap_err();
    assert_eq!(error.to_string(), "producer stopped");
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::FailedTransaction)
    );
    assert_eq!(connection.transaction_marker(), Some(marker));
}

#[test]
fn binary_copy_requires_one_exact_row_count_receipt() {
    for (tags, success) in [
        (vec![b"COPY 1\0".as_slice()], true),
        (vec![b"COPY 0\0".as_slice()], false),
        (vec![b"COPY\0".as_slice()], false),
        (vec![], false),
        (vec![b"COPY 1\0".as_slice(), b"COPY 1\0".as_slice()], false),
    ] {
        let mut messages = vec![
            frame(b'C', b"BEGIN\0"),
            frame(b'Z', b"T"),
            frame(b'G', &[1, 0, 1, 0, 1]),
        ];
        messages.extend(tags.into_iter().map(|tag| frame(b'C', tag)));
        messages.push(frame(b'Z', b"T"));
        let mut session = connection(messages);
        session.query("BEGIN", &mut |_| Ok(())).unwrap();
        let marker = session.transaction_marker();
        let result = session.copy_binary("COPY synthetic FROM STDIN BINARY", |copy| {
            copy.row(&[Some(b"x")])
        });
        assert_eq!(result.is_ok(), success, "{result:?}");
        assert_eq!(
            session.transaction_status(),
            Some(TransactionStatus::InTransaction)
        );
        assert_eq!(session.transaction_marker(), marker);
    }
}

#[test]
fn server_errors_during_commit_are_not_success_even_with_idle_ready() {
    let mut connection = connection(vec![
        frame(b'E', b"SERROR\0C40001\0Mserialization failure\0\0"),
        frame(b'Z', b"I"),
    ]);
    assert!(
        connection
            .query_with_tags("COMMIT", &mut |_| Ok(()))
            .is_err()
    );
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::Idle)
    );
}
