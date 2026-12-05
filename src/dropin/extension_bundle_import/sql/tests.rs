use super::*;
use ibcmd_mssql_extensions::{
    cas::{CasHash, CasStorageRow},
    extension_bundle_stage::{
        BundleChild, BundleMemberCapture, BundlePreflight, RegistryClock, RegistryEpoch,
    },
    mssql_extension_stage::{ConfigInfoIdentity, ExtensionStageRow, generate_configinfo_manifest},
};
use ibcmd_schema::extension_registry::ExtensionRegistryLayout as L;
use uuid::Uuid;

fn packed(bytes: &[u8]) -> Vec<u8> {
    ibcmd_module_blob::deflate_raw(bytes).unwrap()
}

fn envelope(root: CasHash) -> Vec<u8> {
    // Synthetic, read-only test envelope. The adapter must retain the exact
    // original bytes; it does not encode registry rows.
    let mut blob = L::MAGIC.to_vec();
    blob.extend(root.as_bytes());
    let mut body = vec![0; L::MIN_BODY_HEADER_BYTES];
    body[..L::UNSAFE_ENABLED_HEADER.len()].copy_from_slice(&L::UNSAFE_ENABLED_HEADER);
    body[L::SAFE_MODE] = 0x82;
    body[L::SECURITY_PROFILE] = L::EMPTY_STRING_MARKER;
    body[L::SECURITY_PROFILE + 1] = L::UTF8_MARKER;
    body[L::SECURITY_PROFILE + 2] = 1;
    blob.extend(body);
    blob.extend(b"x");
    blob.extend([L::EMPTY_STRING_MARKER, 0x82, 0x81, 0x20]);
    blob
}

fn test_plan(backend: BundleBackend, profile: Profile, changed: bool) -> BundleStagePlan {
    let mut members = Vec::new();
    let mut children = Vec::new();
    for (i, name) in [(1u8, "First"), (2, "Second")] {
        let id = Uuid::from_u128(u128::from(i));
        let rows = vec![ExtensionStageRow::new(id.to_string(), packed(&[i]))];
        let identity = ConfigInfoIdentity {
            storage_format: profile.storage_format(),
            configuration_id: id,
            descriptor: Vec::new(),
        };
        let manifest = packed(&generate_configinfo_manifest(&identity, &rows).unwrap());
        let root = CasHash::for_packed_bytes(&manifest);
        let (epoch, clock) = match backend {
            BundleBackend::Postgres => (
                RegistryEpoch::Postgres(2),
                RegistryClock::Postgres("0001-01-01 00:00:00".into()),
            ),
            BundleBackend::Mssql => (
                RegistryEpoch::Mssql(2u64.to_be_bytes()),
                RegistryClock::Mssql("2001-01-01T00:00:00".into()),
            ),
            _ => unreachable!(),
        };
        members.push(BundleMemberCapture {
            physical_id: [i; 16],
            name: name.into(),
            order: i64::from(i),
            purpose: 0,
            scope: 1,
            distributed: false,
            epoch,
            update_time: clock,
            master_node: L::EMPTY_FILE_MASTER_NODE.into(),
            zipped_info: envelope(root),
            active_rows: vec![
                CasStorageRow::new(root, manifest),
                CasStorageRow::new(
                    CasHash::for_packed_bytes(&rows[0].binary_data),
                    rows[0].binary_data.clone(),
                ),
            ],
        });
        let mut content_rows = rows;
        if changed {
            content_rows[0].binary_data = packed(&[i, 0]);
        }
        children.push(BundleChild {
            name: name.into(),
            content_rows,
        });
    }
    BundlePreflight::new(
        BundleCapture {
            backend,
            profile,
            target_generation: [1; 32],
            base_generation: [2; 32],
            staged_rows: 0,
            members,
        },
        children.iter().map(|c| c.name.clone()),
    )
    .unwrap()
    .finish(children)
    .unwrap()
}

struct MockHeld {
    captured: BundleCapture,
    stage: Vec<PhysicalPart>,
    calls: Vec<&'static str>,
    fail_insert: Option<usize>,
    corrupt_readback: bool,
    retained_drift: bool,
}

impl MockHeld {
    fn new(plan: &BundleStagePlan) -> Self {
        Self {
            captured: plan.preimage().clone(),
            stage: Vec::new(),
            calls: Vec::new(),
            fail_insert: None,
            corrupt_readback: false,
            retained_drift: false,
        }
    }
}

impl HeldStage for MockHeld {
    fn capture(&mut self, profile: Profile, empty: bool) -> Result<BundleCapture> {
        self.calls.push(if empty { "before" } else { "after" });
        assert_eq!(profile, self.captured.profile);
        if empty {
            ensure!(self.stage.is_empty(), "dirty stage");
        }
        let mut observed = self.captured.clone();
        observed.staged_rows = self.stage.len();
        if !empty && self.retained_drift {
            observed.base_generation[0] ^= 1;
        }
        Ok(observed)
    }
    fn clock(&mut self) -> Result<String> {
        self.calls.push("clock");
        Ok(match self.captured.backend {
            BundleBackend::Postgres => "2026-12-05 12:34:56",
            BundleBackend::Mssql => "4026-12-05T12:34:56",
            _ => unreachable!(),
        }
        .into())
    }
    fn insert(&mut self, name: &str, clock: &str, row: &ExtensionStageRow) -> Result<()> {
        self.calls.push("insert");
        ensure!(
            self.fail_insert != Some(self.stage.len()),
            "injected later write failure"
        );
        self.stage.push(PhysicalPart {
            name: name.into(),
            part: u32::try_from(row.part_no)?,
            creation: clock.into(),
            modified: clock.into(),
            attributes: u32::try_from(row.attributes)?,
            size: row.data_size(),
            bytes: row.binary_data.clone(),
        });
        Ok(())
    }
    fn read_stage(&mut self, each: &mut dyn FnMut(PhysicalPart) -> Result<()>) -> Result<()> {
        self.calls.push("stage-readback");
        for mut row in self.stage.iter().rev().cloned() {
            if self.corrupt_readback {
                row.modified.push('X');
            }
            each(row)?;
        }
        Ok(())
    }
}

#[test]
fn complete_sql_stage_checks_source_and_exact_preimage_then_writes_all_rows_and_rechecks() {
    for backend in [BundleBackend::Postgres, BundleBackend::Mssql] {
        for profile in Profile::ALL {
            let plan = test_plan(backend, profile, true);
            let mut mock = MockHeld::new(&plan);
            let mut checks = 0;
            publish_held(&mut mock, &plan, &mut || {
                checks += 1;
                Ok(())
            })
            .unwrap();
            assert_eq!(checks, 2);
            assert_eq!(mock.stage.len(), plan.physical_rows().len());
            assert_eq!(
                mock.calls,
                [
                    "before",
                    "clock",
                    "insert",
                    "insert",
                    "insert",
                    "insert",
                    "stage-readback",
                    "after"
                ]
            );
            for desired in plan.physical_rows() {
                let actual = mock
                    .stage
                    .iter()
                    .find(|r| r.name == desired.file_name)
                    .unwrap();
                assert_eq!(actual.bytes, desired.row.binary_data);
                assert_eq!(actual.size, desired.row.data_size());
                assert_eq!(actual.attributes, 0);
                assert_eq!(actual.part, 0);
                assert_eq!(actual.creation, actual.modified);
            }
        }
    }
}

#[test]
fn no_stage_or_stale_sources_are_noops_and_failures_never_return_success() {
    let unchanged = test_plan(BundleBackend::Mssql, Profile::V8327, false);
    let mut mock = MockHeld::new(&unchanged);
    publish_held(&mut mock, &unchanged, &mut || Ok(())).unwrap();
    assert_eq!(mock.calls, ["before"]);
    assert!(mock.stage.is_empty());
    let plan = test_plan(BundleBackend::Postgres, Profile::V851529, true);
    for mode in 0..6 {
        let mut mock = MockHeld::new(&plan);
        match mode {
            0 => mock.captured.target_generation[0] ^= 1,
            1 => mock.captured.members[1].zipped_info.push(0),
            2 => (),
            3 => mock.fail_insert = Some(2),
            4 => mock.corrupt_readback = true,
            _ => mock.retained_drift = true,
        }
        let result = publish_held(&mut mock, &plan, &mut || {
            ensure!(mode != 2, "stale source");
            Ok(())
        });
        assert!(result.is_err(), "mode {mode}");
        if mode <= 2 {
            assert!(mock.stage.is_empty());
            assert!(!mock.calls.contains(&"insert"));
        }
    }
    let mut mock = MockHeld::new(&plan);
    let mut checks = 0;
    assert!(
        publish_held(&mut mock, &plan, &mut || {
            checks += 1;
            ensure!(checks == 1, "late source drift");
            Ok(())
        })
        .is_err()
    );
    assert_eq!(checks, 2);
}

fn part(name: &str, part: u32, total: u64, bytes: &[u8]) -> PhysicalPart {
    PhysicalPart {
        name: name.into(),
        part,
        creation: "2026-12-05 12:34:56".into(),
        modified: "2026-12-05 12:34:56".into(),
        attributes: 0,
        size: total,
        bytes: bytes.to_vec(),
    }
}

#[test]
fn complete_physical_census_binds_every_header_and_byte_without_row_order() {
    let rows = [part("Root", 0, 3, b"ab"), part("Root", 1, 3, b"c")];
    let make = |rows: Vec<PhysicalPart>| -> Result<[u8; 32]> {
        let mut census = PhysicalCensus::default();
        for row in rows {
            census.add(row)?;
        }
        census.finish()
    };
    let expected = make(rows.to_vec()).unwrap();
    assert_eq!(
        expected,
        make(rows.iter().rev().cloned().collect()).unwrap()
    );
    let mut changed = rows.clone();
    changed[0].modified.push('0');
    assert_ne!(expected, make(changed.to_vec()).unwrap());
    let mut changed = rows.clone();
    changed[1].bytes[0] ^= 1;
    assert_ne!(expected, make(changed.to_vec()).unwrap());
    assert!(make(vec![rows[0].clone()]).is_err());
    assert!(make(vec![rows[0].clone(), rows[0].clone()]).is_err());
    assert!(make(vec![rows[0].clone(), part("ROOT ", 1, 3, b"c")]).is_err());
    assert!(make(vec![rows[0].clone(), part("Root", 2, 3, b"c")]).is_err());
}

#[test]
fn stage_only_write_lock_preserves_existing_read_lock_coverage() {
    let script = mssql_stage_work("synthetic", true).unwrap();
    assert!(script.contains("BEGIN TRANSACTION"));
    assert!(script.contains("dbo.[ConfigCASSave] WITH (TABLOCKX,HOLDLOCK)"));
    for table in [
        "_ExtensionsInfo",
        "Config",
        "ConfigCAS",
        "Params",
        "_YearOffset",
    ] {
        assert!(script.contains(&format!("dbo.[{table}] WITH (TABLOCK,HOLDLOCK)")));
    }
    assert!(
        script.contains("sys.security_predicates")
            && script.contains("dbo.ConfigCASSave")
            && script.contains("sys.triggers")
    );
    assert_eq!(script.matches("TABLOCKX").count(), 1);
    let locks = pg_stage_locks(true);
    assert!(
        locks
            .iter()
            .any(|q| q == "LOCK TABLE public.configcassave IN ACCESS EXCLUSIVE MODE NOWAIT")
    );
    assert!(
        locks
            .iter()
            .any(|q| q.contains("public.configcas,") && q.contains("IN SHARE MODE NOWAIT"))
    );
    assert_eq!(
        locks
            .iter()
            .filter(|q| q.contains("ACCESS EXCLUSIVE"))
            .count(),
        1
    );
}
