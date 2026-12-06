use ibcmd_config_apply::mssql_config_apply::versions::deflate_row;
use ibcmd_config_apply::snapshot::{
    ActiveConfiguration, ConfigurationSnapshot, SchemaState, StageIdentity, StoredRow,
    StoredTimestamp,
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
fn selected_stage_refuses_unresolved_dynamic_params_aliases() {
    let mut source = snapshot();
    source.validate_selected_storage().unwrap();
    for name in ["sample_dynupdate_history", "sample_DYNUPDATE_history"] {
        source.params = vec![row(name, b"opaque")];
        assert!(source.validate_selected_storage().is_err());
    }
}

#[test]
fn prepared_stage_identity_binds_whole_parts_independent_of_order_and_storage_clock() {
    let mut s = snapshot();
    let parts = [row("multipart", b"a"), row("multipart", b"b")];
    for (index, mut part) in parts.into_iter().enumerate() {
        part.part = index as u32;
        part.data_size = 2;
        s.staged.push(part);
    }
    let identity = StageIdentity::from_stored(&s.staged).unwrap();
    assert!(!identity.is_empty());
    identity.require_first(&s).unwrap();
    let mut ordered_differently = s.clone();
    ordered_differently.staged.reverse();
    ordered_differently.staged[0].creation = StoredTimestamp::SqlServer("2026-12-06".into());
    assert_eq!(
        StageIdentity::from_stored(&ordered_differently.staged).unwrap(),
        identity
    );
    assert_ne!(
        ordered_differently.fingerprint().unwrap(),
        s.fingerprint().unwrap()
    );
    for change in 0..6 {
        let mut changed = s.clone();
        let part = changed.staged.last_mut().unwrap();
        match change {
            0 => part.name.push('x'),
            1 => part.part += 1,
            2 => part.attributes ^= 1,
            3 => part.data_size += 1,
            4 => part.bytes[0] ^= 1,
            _ => changed.staged.pop().map(|_| ()).unwrap(),
        }
        assert!(identity.require_first(&changed).is_err());
    }
    let mut duplicate = s.clone();
    duplicate.staged.push(s.staged[0].clone());
    assert!(StageIdentity::from_stored(&duplicate.staged).is_err());
    let mut active = s.clone();
    active.active = s.staged.clone();
    assert!(identity.require_first(&active).is_err());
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
fn snapshot_versions_require_the_complete_compressed_stream() {
    let mut s = snapshot();
    let version = s.staged.iter_mut().find(|r| r.name == "versions").unwrap();
    version.bytes.push(42);
    version.data_size = version.bytes.len() as u64;
    assert!(s.validate().is_err());

    let mut s = snapshot();
    let version = s.staged.iter_mut().find(|r| r.name == "versions").unwrap();
    version.bytes =
        deflate_row(b"{1,18446744073709551615,\"\",11111111-1111-4111-8111-111111111111}").unwrap();
    version.data_size = version.bytes.len() as u64;
    assert!(s.validate().is_err());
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
        assert!(sql.contains(&format!(
            "SELECT @ibcmd817_snapshot_count = COUNT_BIG(*) FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK) OPTION (EXPAND VIEWS);"
        )));
        assert!(sql.contains(&format!(
            "IF @ibcmd817_snapshot_count <> {count} THROW 57304, '{table} snapshot row count changed'"
        )));
        assert!(sql.contains(&format!("{actual} EXCEPT SELECT * FROM {expected}")));
        assert!(
            sql.contains(&format!("SELECT * FROM {expected} EXCEPT {actual}")),
            "{table} is missing expected-minus-actual comparison"
        );
    }
    for (table, count) in [("DBSchema", 1), ("SchemaStorage", s.schema_storage.len())] {
        assert!(sql.contains(&format!(
            "SELECT @ibcmd817_snapshot_count = COUNT_BIG(*) FROM dbo.{table} WITH (TABLOCKX, HOLDLOCK) OPTION (EXPAND VIEWS);"
        )));
        assert!(sql.contains(&format!(
            "IF @ibcmd817_snapshot_count <> {count} THROW 57304, '{table} snapshot row count changed'"
        )));
    }
}
