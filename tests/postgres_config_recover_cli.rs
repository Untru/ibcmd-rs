use std::process::Command;

use crate::common::temp_dir;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        .env("PATH", "")
        .env_remove("IBCMD_DB_PSW")
        .output()
        .unwrap()
}

#[test]
fn own_recovery_is_explicit_and_validates_targets_without_native_tools() {
    let help = run(&["postgres-config-recover", "--help"]);
    assert!(help.status.success(), "{help:?}");
    let text = String::from_utf8_lossy(&help.stdout);
    for option in ["--db-server", "--db-name", "--db-pwd-env", "--settings"] {
        assert!(text.contains(option), "{text}");
    }
    let out = temp_dir("postgres-config-recover-cli");
    let artifact = out.join("absent-artifact");
    let failed = run(&[
        "postgres-config-recover",
        artifact.to_str().unwrap(),
        "--db-name=owned",
        "--db-server=127.0.0.1 port=0",
        "--db-pwd=synthetic-not-a-credential",
    ]);
    assert!(!failed.status.success());
    let text = format!("{failed:?}");
    assert!(!text.contains("synthetic-not-a-credential"), "{text}");
    assert!(!artifact.exists());
}

#[test]
fn own_finalize_is_explicit_and_keeps_credentials_out_of_failure() {
    let help = run(&["postgres-config-finalize", "--help"]);
    assert!(help.status.success(), "{help:?}");
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(
        text.contains("--db-pwd-env") && text.contains("<ARTIFACT>"),
        "{text}"
    );
    let out = temp_dir("postgres-config-finalize-cli");
    let artifact = out.join("absent-artifact");
    let failed = run(&[
        "postgres-config-finalize",
        artifact.to_str().unwrap(),
        "--db-name=owned",
        "--db-server=127.0.0.1 port=0",
        "--db-pwd=synthetic-not-a-credential",
    ]);
    assert!(!failed.status.success());
    assert!(!format!("{failed:?}").contains("synthetic-not-a-credential"));
    assert!(!artifact.exists());
}
