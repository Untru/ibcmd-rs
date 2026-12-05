use super::*;

#[test]
fn source_hash_is_rechecked_after_the_last_caller_callback() {
    let path = std::env::temp_dir().join(format!(
        "filedb-final-snapshot-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&path).unwrap();
    let _scratch = crate::test_scratch::TestScratch::adopt(&path);
    let mut original = Vec::new();
    flate2::read::GzDecoder::new(
        File::open(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/file-infobase/tiny.1CD.gz"),
        )
        .unwrap(),
    )
    .read_to_end(&mut original)
    .unwrap();
    let data = path.join(DATA_FILE);
    fs::write(&data, &original).unwrap();
    fs::write(backup_file(&path), b"previous recovery generation").unwrap();
    let mut session = open_for_write(&path).unwrap();
    let rows = session.config_rows("CONFIG").unwrap();
    let expected = session.snapshot().unwrap();
    // Duplicating the already held descriptor is a deliberate fault injection;
    // the production callback receives metadata only and opens no descriptor.
    let mut injected = session.file.try_clone().unwrap();
    let offset = original.len() as u64 - 1;
    let mut calls = 0;
    let error = session
        .mutate_at_snapshot_guarded(
            &expected,
            &[Mutation::Config {
                table: "CONFIGSAVE",
                rows: &rows,
            }],
            |_| {
                calls += 1;
                if calls == 2 {
                    injected.seek(SeekFrom::Start(offset))?;
                    injected.write_all(&[original[offset as usize] ^ 1])?;
                    injected.sync_all()?;
                }
                Ok(())
            },
        )
        .unwrap_err();
    drop(injected);
    assert_eq!(calls, 2);
    assert!(error.to_string().contains("source snapshot"), "{error}");
    original[offset as usize] ^= 1;
    assert_eq!(
        fs::read(&data).unwrap(),
        original,
        "only the injected source edit remains"
    );
    assert_eq!(
        fs::read(backup_file(&path)).unwrap(),
        b"previous recovery generation"
    );
    assert_eq!(fs::read_dir(&path).unwrap().count(), 2);
}
