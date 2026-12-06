use ibcmd_config_apply::mssql_config_apply::versions::deflate_row;
use ibcmd_config_apply::snapshot::{
    ActiveConfiguration, ConfigurationSnapshot, SchemaState, StoredRow, StoredTimestamp,
};

fn row(name: &str, bytes: &[u8]) -> StoredRow {
    StoredRow {
        name: name.to_owned(),
        part: 0,
        creation: StoredTimestamp::File([0; 7]),
        modified: StoredTimestamp::File([0; 7]),
        attributes: 0,
        data_size: bytes.len() as u64,
        bytes: bytes.to_vec(),
    }
}

fn snapshot() -> ConfigurationSnapshot {
    let generation = "11111111-1111-4111-8111-111111111111";
    let root = "22222222-2222-4222-8222-222222222222";
    let pack = |text: &str| deflate_row(text.as_bytes()).unwrap();
    ConfigurationSnapshot {
        active: vec![],
        staged: vec![
            row("root", &pack(&format!("{{2,{root},}}"))),
            row(root, &pack("{descriptor}")),
            row("version", &pack("{{216,0,{80327,0}}}")),
            row("versions", &pack(&format!("{{1,1,\"\",{generation}}}"))),
        ],
        params: vec![],
        files: vec![],
        published_schema: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
        schema_storage: vec![SchemaState {
            id: 0,
            status: 100,
            current_schema: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
            new_generation_created: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
            new_generation_dropped: b"\xef\xbb\xbf{0,\r\n{0}\r\n}".to_vec(),
        }],
    }
}

#[test]
fn an_empty_active_configuration_has_no_fabricated_generation() {
    let s = snapshot();
    let state = s.validate().unwrap();
    assert!(matches!(state.active, ActiveConfiguration::Uninitialized));
    assert!(state.is_first_application());
    assert_eq!(
        state.staged.unwrap().generation.to_string(),
        "11111111-1111-4111-8111-111111111111"
    );
}

#[test]
fn complete_versions_have_no_arbitrary_inflated_size_limit() {
    let mut s = snapshot();
    let mut plain = vec![b' '; 64 * 1024 * 1024 + 1];
    plain.extend_from_slice(b"{1,1,\"\",11111111-1111-4111-8111-111111111111}");
    let bytes = deflate_row(&plain).unwrap();
    *s.staged
        .iter_mut()
        .find(|row| row.name == "versions")
        .unwrap() = row("versions", &bytes);
    assert!(s.validate().is_ok());
}

#[test]
fn corrupt_declared_versions_count_returns_error_without_allocation_panic() {
    let mut s = snapshot();
    let plain = format!(
        "{{1,{},\"\",11111111-1111-4111-8111-111111111111}}",
        usize::MAX
    );
    *s.staged
        .iter_mut()
        .find(|row| row.name == "versions")
        .unwrap() = row("versions", &deflate_row(plain.as_bytes()).unwrap());
    let result = std::panic::catch_unwind(|| s.validate());
    assert!(
        result.is_ok(),
        "declared count must not control pre-validation allocation"
    );
    assert!(result.unwrap().is_err());
}

#[test]
fn a_versions_stream_must_end_without_trailing_bytes() {
    let mut s = snapshot();
    let versions = s
        .staged
        .iter_mut()
        .find(|row| row.name == "versions")
        .unwrap();
    versions.bytes.extend_from_slice(b"trailing bytes");
    versions.data_size = versions.bytes.len() as u64;
    assert!(s.validate().is_err());
}

#[test]
fn nonempty_active_without_versions_is_corrupt_not_initial() {
    let mut s = snapshot();
    s.active.push(row("root", b"partial"));
    assert!(s.validate().unwrap_err().to_string().contains("versions"));
}

#[test]
fn first_application_needs_every_service_row_and_root_descriptor() {
    for name in [
        "root",
        "version",
        "versions",
        "22222222-2222-4222-8222-222222222222",
    ] {
        let mut s = snapshot();
        s.staged.retain(|r| r.name != name);
        assert!(s.validate().is_err(), "accepted missing {name}");
    }
}

#[test]
fn idle_schema_and_exact_published_schema_are_required() {
    let mut s = snapshot();
    s.schema_storage[0].status = 200;
    assert!(s.validate().is_err());
    let mut s = snapshot();
    s.schema_storage[0].current_schema.push(b' ');
    assert!(s.validate().is_err());
    let mut s = snapshot();
    s.schema_storage[0].new_generation_created.push(b' ');
    assert!(s.validate().is_err());
}

#[test]
fn headers_and_backend_timestamp_representations_are_bound() {
    let s = snapshot();
    let expected = s.fingerprint().unwrap();
    for change in 0..5 {
        let mut changed = s.clone();
        match change {
            0 => changed.staged[0].attributes += 1,
            1 => changed.staged[0].creation = StoredTimestamp::SqlServer("2026-12-01".into()),
            2 => changed.staged[0].modified = StoredTimestamp::PostgreSql("2026-12-01".into()),
            3 => changed.params.push(row("added", b"value")),
            _ => changed.schema_storage.push(SchemaState {
                id: 1,
                ..changed.schema_storage[0].clone()
            }),
        }
        assert_ne!(changed.fingerprint().unwrap(), expected);
    }
    let mut changed = s.clone();
    changed.staged.reverse();
    assert_eq!(changed.fingerprint().unwrap(), expected);
}

#[test]
fn duplicates_and_incomplete_parts_cannot_be_snapshotted() {
    let s = snapshot();
    let mut duplicate = s.clone();
    let mut r = duplicate.staged[0].clone();
    r.name = r.name.to_uppercase();
    duplicate.staged.push(r);
    assert!(duplicate.fingerprint().is_err());
    let mut missing = s.clone();
    missing.staged[0].part = 1;
    assert!(missing.validate().is_err());
    let mut size = s;
    size.staged[0].data_size += 1;
    assert!(size.validate().is_err());
}

#[test]
fn multipart_rows_bind_and_reassemble_every_part() {
    let mut s = snapshot();
    let bytes = s.staged[0].bytes.clone();
    s.staged[0].bytes = bytes[..4].to_vec();
    let mut tail = s.staged[0].clone();
    tail.part = 1;
    tail.bytes = bytes[4..].to_vec();
    s.staged.push(tail);
    assert!(s.validate().unwrap().is_first_application());
    let expected = s.fingerprint().unwrap();
    s.staged.last_mut().unwrap().modified = StoredTimestamp::File([1; 7]);
    assert_ne!(s.fingerprint().unwrap(), expected);
}

#[test]
fn staged_generation_cannot_reuse_active_generation() {
    let mut s = snapshot();
    s.active = s.staged.clone();
    assert!(s.validate().unwrap_err().to_string().contains("generation"));
    s.staged.clear();
    let state = s.validate().unwrap();
    assert!(matches!(state.active, ActiveConfiguration::Applied(_)));
    assert!(state.staged.is_none());
    assert!(!state.is_first_application());
}

#[test]
fn only_a_complete_unchanged_stage_with_explicit_empty_deletions_reuses_generation() {
    let mut s = snapshot();
    s.active = s.staged.clone();
    s.staged
        .push(row("deleted", &deflate_row(b"\xef\xbb\xbf0").unwrap()));
    assert!(s.validate().is_ok());

    for edit in 0..6 {
        let mut changed = s.clone();
        match edit {
            0 => changed.staged.retain(|r| r.name != "root"),
            1 => changed.staged.push(row("surplus", b"new")),
            2 => {
                let descriptor = changed
                    .staged
                    .iter_mut()
                    .find(|r| r.name == "22222222-2222-4222-8222-222222222222")
                    .unwrap();
                descriptor.bytes = deflate_row(b"{changed}").unwrap();
                descriptor.data_size = descriptor.bytes.len() as u64;
            }
            3 => {
                changed
                    .staged
                    .iter_mut()
                    .find(|r| r.name == "version")
                    .unwrap()
                    .attributes = 1
            }
            4 => {
                *changed
                    .staged
                    .iter_mut()
                    .find(|r| r.name == "deleted")
                    .unwrap() = row("deleted", &deflate_row(b"1").unwrap())
            }
            _ => changed.staged.retain(|r| r.name != "deleted"),
        }
        assert!(
            changed.validate().is_err(),
            "accepted same-generation mutation {edit}"
        );
    }
}

#[test]
fn malformed_versions_and_duplicate_entries_are_not_an_initial_stage() {
    for text in [
        "{bad}",
        "{1,3,\"\",11111111-1111-4111-8111-111111111111,\"root\",22222222-2222-4222-8222-222222222222,\"ROOT\",33333333-3333-4333-8333-333333333333}",
    ] {
        let mut s = snapshot();
        s.staged.retain(|r| r.name != "versions");
        s.staged
            .push(row("versions", &deflate_row(text.as_bytes()).unwrap()));
        assert!(s.validate().is_err());
    }
}

#[test]
fn a_dynamic_marker_does_not_turn_a_lost_configuration_into_first_apply() {
    let mut s = snapshot();
    s.params.push(row(
        "DynamicallyUpdated",
        b"{0,1,11111111-1111-4111-8111-111111111111}",
    ));
    assert!(s.validate().unwrap_err().to_string().contains("history"));
}

#[test]
fn identical_corrupt_schema_copies_and_duplicate_schema_ids_are_rejected() {
    let mut s = snapshot();
    s.published_schema = b"{bad}".to_vec();
    s.schema_storage[0].current_schema = s.published_schema.clone();
    assert!(s.validate().is_err());
    let mut s = snapshot();
    s.schema_storage.push(s.schema_storage[0].clone());
    assert!(s.validate().is_err());
    assert!(s.fingerprint().is_err());
}

#[test]
fn mssql_guard_compares_each_complete_physical_row_set_in_both_directions() {
    // A count and only actual-minus-expected cannot establish equality if
    // a damaged physical table contains a duplicate in place of a missing
    // expected row. Prove that every bound projection is compared both ways.
    let mut s = snapshot();
    s.active.push(row("active", b"a"));
    s.params.push(row("param", b"p"));
    s.files.push(row("file", b"f"));
    for rows in [&mut s.active, &mut s.staged, &mut s.params, &mut s.files] {
        for row in rows {
            row.creation = StoredTimestamp::SqlServer("4026-12-01T01:02:03".into());
            row.modified = StoredTimestamp::SqlServer("4026-12-01T04:05:06".into());
        }
    }
    let sql = ibcmd_config_apply::snapshot::mssql::guard_sql(&s).unwrap();
    for (table, count) in [
        ("Config", 1),
        ("ConfigSave", 4),
        ("Params", 1),
        ("Files", 1),
    ] {
        let expected = format!("#ibcmd817_snapshot_{table}");
        let actual = format!(
            "SELECT FileName COLLATE Latin1_General_100_BIN2, HASHBYTES('SHA2_256',CONVERT(varbinary(256),FileName)), PartNo, CONVERT(varchar(33),Creation,126) COLLATE Latin1_General_100_BIN2, CONVERT(varchar(33),Modified,126) COLLATE Latin1_General_100_BIN2, Attributes, DataSize, CONVERT(bigint,DATALENGTH(BinaryData)), HASHBYTES('SHA2_256',BinaryData) FROM dbo.{table}"
        );
        assert!(sql.contains(&format!("FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK)")));
        assert!(sql.contains(&format!(
            "(SELECT COUNT_BIG(*) FROM dbo.{table}) <> {count}"
        )));
        assert!(sql.contains(&format!("{actual} EXCEPT SELECT * FROM {expected}")));
        assert!(
            sql.contains(&format!("SELECT * FROM {expected} EXCEPT {actual}")),
            "{table} is missing expected-minus-actual comparison"
        );
    }
}
