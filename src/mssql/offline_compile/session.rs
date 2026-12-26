use super::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock};

/// One compilation owns all its inputs. Rayon can execute two compilations
/// on the same worker, so bind the context around each task, not the pool.
pub(super) struct Session {
    rows: std::collections::HashMap<String, Vec<u8>>,
    root: PathBuf,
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
        Arc::new(Self {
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
        ibcmd_form_writer::with_constant_flags(constants, work)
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
