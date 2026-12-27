use super::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock};

/// One compilation owns all its inputs. Rayon can execute two compilations
/// on the same worker, so bind the context around each task, not the pool.
pub(super) struct Session {
    rows: std::collections::HashMap<String, Vec<u8>>,
    root: PathBuf,
    pub(super) layout_8_3: bool,
    constants: OnceLock<Vec<String>>,
    skipped: Mutex<Vec<String>>,
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<Session>>> = const { RefCell::new(None) };
    static LAST_SKIPPED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

impl Session {
    pub(super) fn new(root: &Path, rows: std::collections::HashMap<String, Vec<u8>>) -> Arc<Self> {
        LAST_SKIPPED.set(Vec::new());
        let layout_8_3 = std::fs::read(root.join("Configuration.xml"))
            .ok()
            .and_then(|bytes| source_xml_version_from_bytes(&bytes).ok().flatten())
            .as_deref()
            == Some("2.21")
            && !crate::metadata_model::common::tree_stores_layout_8_5_1(root);
        Arc::new(Self {
            layout_8_3,
            rows,
            root: root.to_owned(),
            constants: OnceLock::new(),
            skipped: Mutex::default(),
        })
    }

    pub(super) fn run<T>(self: &Arc<Self>, work: impl FnOnce() -> T) -> T {
        struct Restore(Option<Arc<Session>>);
        impl Drop for Restore {
            fn drop(&mut self) {
                CURRENT.set(self.0.take());
            }
        }
        let _restore = Restore(CURRENT.replace(Some(Arc::clone(self))));
        ibcmd_form_writer::with_container_settings(constants, self.layout_8_3, work)
    }

    pub(super) fn finish(&self) {
        LAST_SKIPPED.set(
            self.skipped
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        );
    }
}

fn constants() -> Vec<String> {
    let current = CURRENT
        .with_borrow(Clone::clone)
        .expect("bound offline compiler");
    current
        .constants
        .get_or_init(|| {
            ibcmd_form_writer::constant_flags_override().unwrap_or_else(|| {
                target_always_used_constants(
                    &SqlExec::detached(DETACHED),
                    OFFLINE_DATABASE,
                    Some(&current.root),
                )
            })
        })
        .clone()
}

pub(in crate::mssql) fn row(name: &str) -> Result<Option<Vec<u8>>> {
    CURRENT.with_borrow(|slot| {
        let session = slot
            .as_ref()
            .context("missing offline compilation context")?;
        Ok(session.rows.get(name).cloned())
    })
}

pub(in crate::mssql) fn active() -> bool {
    CURRENT.with_borrow(Option::is_some)
}

pub(in crate::mssql) fn note_skipped(what: String) {
    CURRENT.with_borrow(|slot| {
        if let Some(session) = slot {
            session
                .skipped
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(what);
        }
    });
}

/// Bodies skipped by the last successful offline compilation on the calling thread.
pub fn skipped_bodies() -> Vec<String> {
    LAST_SKIPPED.with_borrow(Clone::clone)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptors_follow_each_snapshot_at_a_reused_path() {
        let root = crate::test_scratch::TestScratch::new("editor-layout");
        let make = |mode: &str| {
            let xml =
                include_str!("../../../tests/fixtures/file-infobase/tiny-source/Configuration.xml")
                    .replace(
                        "<CompatibilityMode>Version8_5_1",
                        &format!("<CompatibilityMode>{mode}"),
                    );
            std::fs::write(root.join("Configuration.xml"), xml).unwrap();
            let mut context = crate::metadata_model::DescriptorContext::standalone("2.21");
            context.root = root.to_path_buf();
            context.source = MetadataSourceContext::new(root.to_path_buf());
            context
        };
        let modern = make("Version8_5_1");
        let stores_modern = crate::metadata_model::common::stores_layout_8_5_1;
        assert!(stores_modern(&modern));
        let legacy = make("Version8_3_27");
        assert!(!stores_modern(&legacy));
        assert!(stores_modern(&modern));
    }

    #[test]
    fn layout_follows_each_tree_even_when_the_path_is_reused() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        std::fs::create_dir(&root).unwrap();
        let configuration = root.join("Configuration.xml");
        let make = |mode: &str| {
            let xml =
                include_str!("../../../tests/fixtures/file-infobase/tiny-source/Configuration.xml")
                    .replace(
                        "<CompatibilityMode>Version8_5_1",
                        &format!("<CompatibilityMode>{mode}"),
                    );
            std::fs::write(&configuration, xml).unwrap();
            Session::new(&root, Default::default())
        };
        let legacy = make("Version8_3_27");
        let current = make("Version8_5_1");
        let layout = ibcmd_form_writer::xml_2_21_in_layout_8_3;
        assert!(legacy.run(layout));
        assert!(!current.run(layout));
        parallel::install(|| {
            (0..64).into_par_iter().for_each(|i| {
                let older = i % 2 == 0;
                let bound = if older { &legacy } else { &current };
                assert_eq!(bound.run(layout), older);
            });
        })
        .unwrap();
    }

    #[test]
    fn concurrent_workers_and_nested_failures_restore_the_callers_base() {
        let session =
            |byte: u8| Session::new(Path::new("."), [("same".to_string(), vec![byte])].into());
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for id in [1, 2] {
                let barrier = &barrier;
                let outer = session(id);
                scope.spawn(move || {
                    barrier.wait();
                    parallel::install(|| {
                        (0..32).into_par_iter().for_each(|_| {
                            outer.run(|| {
                                assert_eq!(
                                    read_config_blob(
                                        &SqlExec::detached(DETACHED),
                                        OFFLINE_DATABASE,
                                        "same"
                                    )
                                    .unwrap(),
                                    Some(vec![id])
                                );
                                assert!(row("missing").unwrap().is_none());
                                note_skipped(id.to_string());
                            })
                        });
                    })
                    .unwrap();
                    outer.finish();
                    assert_eq!(skipped_bodies(), vec![id.to_string(); 32]);
                    let inner = session(3);
                    outer.run(|| {
                        let failed: Result<()> = inner.run(|| {
                            assert_eq!(row("same")?, Some(vec![3]));
                            bail!("invalid edit")
                        });
                        assert!(failed.is_err());
                        assert_eq!(
                            read_config_blob(
                                &SqlExec::detached(DETACHED),
                                OFFLINE_DATABASE,
                                "same"
                            )
                            .unwrap(),
                            Some(vec![id])
                        );
                    });
                    assert!(!active());
                    assert!(row("same").is_err());
                    assert_eq!(Arc::strong_count(&outer), 1);
                });
            }
        });
    }
}
