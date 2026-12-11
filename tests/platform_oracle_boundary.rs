use std::{fs, path::PathBuf, process::Command};

#[path = "support/elf_debug.rs"]
mod elf_debug;

/// Research commands that locate or run an installed platform. The released
/// `infobase config export|import` commands access supported databases directly.
const ORACLE_COMMANDS: &[&str] = &["probe", "profile-run", "dump-sources"];
/// `infobase config` research commands that run the platform's own ibcmd.
const ORACLE_INFOBASE_COMMANDS: &[&str] = &["roundtrip", "sweep"];
const FORBIDDEN_BINARY_MARKERS: &[&[u8]] = &[
    b"ibcmd.exe",
    b"1cv8.exe",
    b"1cv8c.exe",
    b"\\1cv8\\",
    b"/1cv8/",
    b".jar",
    b"org.eclipse",
    b"JNI_CreateJavaVM",
    b"JNIEnv",
    b"JavaVM",
    b"OSGi",
];
const EDT_SOURCE_IDS: &[&[u8]] = &[
    b"org.eclipse.xtext.ui.shared.xtextBuilder",
    b"org.eclipse.xtext.ui.shared.xtextNature",
    b".settings/org.eclipse.core.resources.prefs",
    b".settings/org.eclipse.core.runtime.prefs",
];

fn exclude_declarative_edt_ids(bytes: &mut [u8]) {
    for identifier in EDT_SOURCE_IDS {
        // `memmem` rather than a window scan: the debug test binary scans
        // the whole debug executable, which a window scan takes minutes on.
        let positions: Vec<_> = memchr::memmem::find_iter(bytes, identifier)
            .filter(|&index| {
                identifier.starts_with(b".settings/")
                    || !matches!(
                        bytes.get(index + identifier.len()),
                        Some(b'.' | b'/' | b'$')
                    )
            })
            .collect();
        for index in positions {
            bytes[index..index + identifier.len()].fill(0);
        }
    }
}

#[cfg(windows)]
fn assert_reviewed_windows_observer_source() {
    use sha2::{Digest, Sha256};

    // The marker belongs only to a reviewed, digest-pinned observer identity.
    // The independent release audit also checks for additional source
    // references across the repository. These hashes must be re-reviewed if
    // an identity consumer changes; they are not a general executable waiver.
    let reviewed = [
        (
            include_str!("../crates/ibcmd-mssql-live/src/mssql_managed_worker/native.rs"),
            "7fb629959463773c044610d6e9bb1c47b1c0e31839d307aec0e7bf625d970262",
        ),
        (
            include_str!("../crates/ibcmd-mssql-live/src/mssql_managed_worker/native/observer.rs"),
            "23d4bfbd9b7cf0f09606d1b2f44486ee3c2df671905f073227a206836225f831",
        ),
        (
            include_str!(
                "../crates/ibcmd-mssql-live/src/mssql_managed_worker/native/quarantine.rs"
            ),
            "c6add454d2cc3a89950b90eb40c9f27ee1cad6443a82fae01dc0667e3b2f8449",
        ),
        (
            include_str!("../crates/ibcmd-mssql-live/src/mssql_managed_worker/native/listeners.rs"),
            "c0ee3c3367406372f105ddd4caf7471196dec88f8f3c5ee48877dd28d038b0df",
        ),
    ];
    for (source, expected) in reviewed {
        let normalized = source.replace("\r\n", "\n");
        assert_eq!(
            format!("{:x}", Sha256::digest(normalized.as_bytes())),
            expected,
            "Windows observer identity consumer changed; independent review required"
        );
    }
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(args)
        .env("PATH", "")
        .output()
        .unwrap()
}

#[test]
fn default_cli_has_no_platform_oracle_commands() {
    let output = run(&["--help"]);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();

    for command in ORACLE_COMMANDS {
        assert!(
            !help.lines().any(|line| {
                line.trim_start()
                    .strip_prefix(command)
                    .is_some_and(|tail| tail.starts_with(char::is_whitespace))
            }),
            "default CLI unexpectedly exposes `{command}`:\n{help}"
        );
    }
    assert!(help.contains("convert"));
    assert!(help.contains("cf"));
    assert!(help.contains("compatibility"));
    assert!(help.contains("infobase"));
}

#[test]
fn released_infobase_mode_refuses_rather_than_runs_the_platform() {
    let output = run(&["infobase", "--help"]);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("export"));
    assert!(help.contains("import"));
    for command in ORACLE_INFOBASE_COMMANDS {
        assert!(!help.contains(command), "help names `{command}`:\n{help}");
        // not a command of the release: an incomplete `config`, exit 2 as
        // the platform gives for a command it does not know
        let output = run(&["infobase", "config", command, "--db-name=x"]);
        assert_eq!(output.status.code(), Some(2), "{command}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("Указана неполная команда"), "{stdout}");
    }
    // What only the platform does is refused by name, with no PATH to find
    // it on and nothing launched. `infobase create` and `config apply` are
    // served by ibcmd-rs without the platform; `config apply`'s dynamic update
    // is served since 0.5 (#347), and its extension writes require an explicit
    // verified target.
    for args in [&[
        "infobase",
        "dump",
        "--dbms=MSSQLServer",
        "--db-server=localhost",
        "--db-name=ibcmd_rs_boundary",
    ][..]]
    {
        let output = run(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains("не поддерживается в этой версии ibcmd-rs"),
            "{args:?}: {stderr}"
        );
    }
    // With no PATH, the own direct extension route fails its exact-build
    // guard before any SQL connection or external program. A managed request
    // still fails its verified-target binding guard, never falling back to
    // the platform.
    let missing_target = run(&["infobase", "config", "apply", "--extension=E"]);
    assert_eq!(
        missing_target.status.code(),
        Some(if cfg!(windows) { -1 } else { 255 })
    );
    assert!(
        String::from_utf8(missing_target.stderr)
            .unwrap()
            .contains("не указана информационная база")
    );
    let output = run(&[
        "infobase",
        "config",
        "apply",
        "--extension=E",
        "--dbms=MSSQLServer",
        "--db-server=localhost",
        "--db-name=ibcmd_rs_boundary",
    ]);
    assert_eq!(
        output.status.code(),
        Some(if cfg!(windows) { -1 } else { 255 })
    );
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("ordinary extension apply requires the exact measured platform build")
    );
    let managed = run(&[
        "infobase",
        "config",
        "apply",
        "--extension=E",
        "--infobase-id=00000000-0000-0000-0000-000000000002",
    ]);
    assert_eq!(
        managed.status.code(),
        Some(if cfg!(windows) { -1 } else { 255 })
    );
    assert!(
        String::from_utf8(managed.stderr)
            .unwrap()
            .contains("extension writes require --cluster-id")
    );
}

#[test]
fn default_binary_has_no_known_platform_or_edt_payload_markers() {
    let executable = std::env::var_os("CARGO_BIN_EXE_ibcmd-rs")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_ibcmd-rs")));
    let mut bytes = fs::read(&executable).unwrap();
    elf_debug::exclude_debug_info(&mut bytes).expect("valid ELF debug/runtime section boundaries");
    // Exact source-format IDs are legitimate data; runtime/Java markers remain
    // forbidden. This does not allow Eclipse package names generally.
    exclude_declarative_edt_ids(&mut bytes);

    for marker in FORBIDDEN_BINARY_MARKERS {
        if let Some(offset) = memchr::memmem::find(&bytes, marker) {
            #[cfg(windows)]
            if *marker == b"1cv8c.exe" && memchr::memmem::find_iter(&bytes, marker).count() == 1 {
                assert_reviewed_windows_observer_source();
                continue;
            }
            let start = offset.saturating_sub(32);
            let end = (offset + marker.len() + 32).min(bytes.len());
            panic!(
                "default binary {} contains forbidden marker `{}` at offset {offset:#x}; surrounding bytes: {:02x?}",
                executable.display(),
                String::from_utf8_lossy(marker),
                &bytes[start..end]
            );
        }
    }
}

#[test]
fn declarative_project_ids_do_not_allow_runtime_eclipse_payloads() {
    let mut bytes = b"org.eclipse.xtext.ui.shared.xtextBuilder org.eclipse.equinox.launcher org/eclipse/Foo.class JNI_CreateJavaVM".to_vec();
    exclude_declarative_edt_ids(&mut bytes);
    assert!(
        !bytes
            .windows(EDT_SOURCE_IDS[0].len())
            .any(|part| part == EDT_SOURCE_IDS[0])
    );
    for marker in [b"org.eclipse".as_slice(), b"JNI_CreateJavaVM"] {
        assert!(bytes.windows(marker.len()).any(|part| part == marker));
    }
    for identifier in EDT_SOURCE_IDS {
        for suffix in [b".evil.Launcher".as_slice(), b"/Runtime", b"$Runtime"] {
            if identifier.starts_with(b".settings/") {
                continue;
            }
            let mut extended = [*identifier, suffix].concat();
            exclude_declarative_edt_ids(&mut extended);
            assert!(
                extended
                    .windows(b"org.eclipse".len())
                    .any(|part| part == b"org.eclipse")
            );
        }
    }
    let mut preferences = b".settings/org.eclipse.core.resources.prefs.ibcmd-provenance/ org.eclipse.core.resources.prefs.evil.Launcher".to_vec();
    exclude_declarative_edt_ids(&mut preferences);
    assert!(
        preferences
            .windows(b"org.eclipse.core.resources.prefs.evil".len())
            .any(|part| part == b"org.eclipse.core.resources.prefs.evil")
    );
}
