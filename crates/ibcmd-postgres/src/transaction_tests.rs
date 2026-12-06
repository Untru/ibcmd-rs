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
    }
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
        let mut connection = connection(messages);
        assert!(connection.query("SELECT 1", &mut |_| Ok(())).is_err());
        assert_eq!(connection.transaction_status(), None);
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
        frame(b'G', &[0, 0, 1, 0, 0]),
        frame(b'C', b"COPY 2\0"),
        frame(b'Z', b"T"),
        frame(b'G', &[1, 0, 1, 0, 1]),
        frame(b'E', b"SERROR\0C57014\0Mcopy cancelled\0\0"),
        frame(b'Z', b"E"),
    ]);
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
    let error = connection
        .copy_binary("COPY x FROM STDIN BINARY", |_| bail!("producer stopped"))
        .unwrap_err();
    assert_eq!(error.to_string(), "producer stopped");
    assert_eq!(
        connection.transaction_status(),
        Some(TransactionStatus::FailedTransaction)
    );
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
