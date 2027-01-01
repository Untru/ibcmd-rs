use super::*;
use crate::test_scratch::TestScratch;

fn write_tree(root: &Path, data: &str) -> Result<()> {
    fs::create_dir_all(root.join(".ibcmd"))?;
    fs::create_dir(root.join(data))?;
    fs::write(root.join(".ibcmd/index.tsv"), data)?;
    fs::write(root.join("Configuration.xml"), data)?;
    fs::write(root.join(data).join("file"), data)?;
    Ok(())
}

fn whole(root: &Path, data: &str) -> bool {
    [
        root.join(".ibcmd/index.tsv"),
        root.join("Configuration.xml"),
        root.join(data).join("file"),
    ]
    .iter()
    .all(|path| fs::read_to_string(path).is_ok_and(|value| value == data))
}

fn staged() -> Result<(TestScratch, Overwrite)> {
    let root = TestScratch::new("overwrite");
    write_tree(&root, "before")?;
    let stage = Overwrite::prepare(&root)?;
    write_tree(&stage.tree(), "after")?;
    Ok((root, stage))
}

// Mark, withdraw three entries, rename saving to old, install three, commit.
const LAST: usize = 8;

#[test]
fn each_failed_rename_restores_the_entire_old_tree() -> Result<()> {
    for stop in 0..=LAST {
        let (root, stage) = staged()?;
        let mut step = 0;
        let result = stage.publish_with(|from, to| {
            let current = step;
            step += 1;
            if current == stop {
                // Exercise an actual failed rename with an absent source.
                return rename_directory_new(&root.join("absent"), to);
            }
            rename_directory_new(from, to)
        });
        assert!(result.is_err(), "step {stop}");
        assert!(whole(&root, "before"), "step {stop}");
        assert_eq!(fs::read_dir(&*root)?.count(), 3);
        assert!(!root.join("after").exists());
    }
    Ok(())
}

#[test]
fn stopping_after_each_move_keeps_a_whole_tree_and_fences_retries() -> Result<()> {
    for stop in 1..=LAST {
        let (root, stage) = staged()?;
        let scratch = stage.scratch.clone();
        let mut step = 0;
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            stage.publish_with(|from, to| {
                assert_ne!(step, stop, "simulate loss of the publisher");
                step += 1;
                rename_directory_new(from, to)
            })
        }));
        assert!(stopped.is_err());
        assert!(root.join(OVERWRITE_PENDING).is_file());
        assert!(Overwrite::prepare(&root).is_err());
        assert_eq!(scratch.join("old").exists(), stop > 4);
        let (dir, data) = if stop <= 4 {
            ("tree", "after")
        } else {
            ("old", "before")
        };
        assert!(whole(&scratch.join(dir), data), "step {stop}");
    }
    Ok(())
}

#[test]
fn a_second_failure_during_rollback_stops_before_splitting_both_copies() -> Result<()> {
    for stop in 1..=LAST {
        let (root, stage) = staged()?;
        let scratch = stage.scratch.clone();
        let mut step = 0;
        let error = stage
            .publish_with(|from, to| {
                let current = step;
                step += 1;
                if current == LAST || current == LAST + stop {
                    return Err(std::io::Error::other("injected I/O error"));
                }
                rename_directory_new(from, to)
            })
            .unwrap_err();
        assert!(format!("{error:#}").contains(&scratch.display().to_string()));
        assert!(root.join(OVERWRITE_PENDING).is_file());
        assert!(Overwrite::prepare(&root).is_err());
        assert!(
            whole(&scratch.join("old"), "before") || whole(&scratch.join("tree"), "after"),
            "rollback step {stop}"
        );
    }
    Ok(())
}

#[test]
fn publication_withdraws_the_index_first_and_installs_it_last() -> Result<()> {
    let (root, stage) = staged()?;
    let mut step = 0;
    stage.publish_with(|from, to| {
        assert_eq!(root.join(OVERWRITE_PENDING).exists(), step != 0);
        if (2..LAST).contains(&step) {
            assert!(!root.join(".ibcmd").exists());
        }
        step += 1;
        rename_directory_new(from, to)
    })?;
    assert_eq!(step, LAST + 1);
    assert!(whole(&root, "after"));
    assert_eq!(fs::read_dir(&*root)?.count(), 3);
    Ok(())
}

#[test]
fn a_stop_after_commit_only_leaves_disposable_scratch() -> Result<()> {
    let (root, stage) = staged()?;
    let scratch = stage.scratch.clone();
    let stopped = std::panic::catch_unwind(|| {
        stage.publish_with(|from, to| {
            rename_directory_new(from, to)?;
            assert_ne!(to.file_name().unwrap(), RECEIPT, "stop after commit");
            Ok(())
        })
    });
    assert!(stopped.is_err());
    assert!(whole(&root, "after"));
    assert!(whole(&scratch.join("old"), "before"));
    Overwrite::clean_abandoned(&root)?;
    assert!(!scratch.exists());
    assert!(whole(&root, "after"));
    Ok(())
}

#[test]
fn only_an_abandoned_owned_stage_can_be_reaped() -> Result<()> {
    let (root, mut stage) = staged()?;
    let scratch = stage.scratch.clone();
    assert!(Overwrite::prepare(&root).is_err());
    assert!(whole(&stage.tree(), "after"));
    stage.cleanup = false;
    drop(stage);
    drop(Overwrite::prepare(&root)?);
    assert!(!scratch.exists());
    assert!(whole(&root, "before"));

    fs::create_dir(&scratch)?;
    fs::write(scratch.join("personal"), "keep")?;
    assert!(Overwrite::prepare(&root).is_err());
    assert_eq!(fs::read_to_string(scratch.join("personal"))?, "keep");
    Ok(())
}

#[test]
fn foreign_entries_or_a_mismatched_receipt_prevent_cleanup() -> Result<()> {
    for file in ["personal", RECEIPT, LOCK] {
        let (root, mut stage) = staged()?;
        let scratch = stage.scratch.clone();
        stage.cleanup = false;
        drop(stage);
        fs::write(scratch.join(file), "foreign")?;
        assert!(Overwrite::prepare(&root).is_err());
        assert!(whole(&scratch.join("tree"), "after"));
        assert_eq!(fs::read_to_string(scratch.join(file))?, "foreign");
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn cleanup_refuses_a_link_to_an_owned_stage() -> Result<()> {
    let (root, mut stage) = staged()?;
    let scratch = stage.scratch.clone();
    stage.cleanup = false;
    drop(stage);
    let other = TestScratch::new("overwrite-link");
    std::os::unix::fs::symlink(&scratch, other.join(scratch.file_name().unwrap()))?;
    assert!(Overwrite::prepare(&other).is_err());
    assert!(whole(&scratch.join("tree"), "after"));
    assert!(whole(&root, "before"));
    // Even with the original receipt, an unexpected redirect inside the
    // stage prevents the removal of any of its contents.
    std::os::unix::fs::symlink(&*root, scratch.join("old"))?;
    assert!(Overwrite::prepare(&root).is_err());
    assert!(whole(&scratch.join("tree"), "after"));
    assert!(whole(&root, "before"));
    Ok(())
}
