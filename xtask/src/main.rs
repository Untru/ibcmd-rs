//! `cargo xtask`: the repository's verification loop.
//!
//! People, coding agents and agent hooks run the same commands through this
//! one entry point. `pr-ci` runs the focused pull-request round trip;
//! `ci` mirrors the full offline matrix as far as it runs on one machine.
//! Change these and `.github/workflows/offline-e2e.yml` together.

use std::collections::BTreeSet;
use std::collections::hash_map::DefaultHasher;
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

const USAGE: &str = "\
usage: cargo xtask <task> [--keep-going] [--base <rev>]

  check         the inner loop: format, lint, compile the root package, then
                test the crates and root suites changed since --base
  pr-ci         the focused native round trip on this host
  ci            the full offline checks that run on this machine
  affected      print the test commands for the files changed since --base
  hook-rustfmt  format the .rs file named in an agent PostToolUse payload
  hook-stop     the lint steps of `check` for an agent Stop hook
  temp-left     the last step of `ci`: fail when its test steps left anything
                in their temporary directory, <temp>/ibcmd-ci-<hash>

--base defaults to the merge base of HEAD and origin/master.
Logs of every step: target/xtask/<step>.log";

const ROOT_PACKAGE: &str = "ibcmd-rs";
/// The test target that builds the root suites as modules of one binary
/// (`tests/integration.rs`); a suite outside it is a `[[test]]` of its own.
const ROOT_INTEGRATION: &str = "integration";
const MERGE_WORKFLOW: &str = ".github/workflows/offline-e2e.yml";
/// The names a test run leaves there on purpose: the editor-server corpora
/// the VS Code tests read by name, and the parent the engine's scratch
/// folders share, when it is empty.
const KEPT_TEMP: [&str; 2] = [
    "ibcmd-external-editor-server-protocol",
    "ibcmd-external-editor-server-export",
];
const SHARED_SCRATCH_PARENT: &str = "ibcmd-rs";
const TAIL_LINES: usize = 40;

const NOTE_ROOT_SRC: &str = "src/ changed: run the root suites that cover it \
     (`cargo test --locked -p ibcmd-rs --test integration <suite>:: --no-default-features`, \
     `--test <suite>` for a suite with a `[[test]]` target of its own, \
     unit tests with `--lib <module>`), then `cargo xtask ci`";
const NOTE_SHARED_TESTS: &str =
    "tests/common or tests/fixtures changed: run the suites that use them, or `cargo xtask ci`";
const NOTE_GATES: &str =
    "manifests, workflows, tools, scripts or OpenSpec changed: run `cargo xtask ci`";

const NOTE_ROOT_DEPENDENCY: &str = "the root may be affected by changed workspace dependencies: \
    run the covering root unit tests (`cargo test --locked -p ibcmd-rs --lib <module> --no-default-features`) \
    and integration suites (`cargo test --locked -p ibcmd-rs --test integration <suite>:: --no-default-features`, \
    `--test <suite>` for a standalone target), \
    then `cargo xtask ci`";
const NOTE_DEPENDENCIES_UNAVAILABLE: &str =
    "reverse dependency graph unavailable: conservatively check the root consumers";

fn main() -> ExitCode {
    let mut task = None;
    let mut keep_going = false;
    let mut base = None;
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--keep-going" => keep_going = true,
            "--base" => match args.next() {
                Some(rev) => base = Some(rev),
                None => return usage_error("--base needs a revision"),
            },
            "-h" | "--help" | "help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ if task.is_none() && !arg.starts_with('-') => task = Some(arg),
            _ => return usage_error(&format!("unexpected argument `{arg}`")),
        }
    }
    let root = match repository_root() {
        Ok(root) => root,
        Err(error) => {
            eprintln!("xtask: {error}");
            return ExitCode::FAILURE;
        }
    };
    match task.as_deref() {
        Some("check") => check(&root, base.as_deref(), keep_going),
        Some("pr-ci") => finish(
            run_steps(
                &root,
                &[Step::cargo(
                    "PR native round trip",
                    &[
                        "test",
                        "--locked",
                        "-p",
                        ROOT_PACKAGE,
                        "--test",
                        "coverage_round_trip",
                        "--no-default-features",
                        "--",
                        "--nocapture",
                    ],
                )],
                keep_going,
            ),
            "pr-ci",
            "host round trip only; run cargo xtask ci for the full local gate",
        ),
        Some("ci") => {
            let temp = test_temp(&root);
            let _ = fs::remove_dir_all(&temp);
            if let Err(error) = fs::create_dir_all(&temp) {
                eprintln!("xtask: cannot create {}: {error}", temp.display());
                return ExitCode::FAILURE;
            }
            finish(
                run_steps(&root, &ci_steps(&root), keep_going),
                "ci",
                CI_NOT_RUN,
            )
        }
        Some("affected") => print_affected(&root, base.as_deref()),
        Some("hook-rustfmt") => hook_rustfmt(&root),
        Some("hook-stop") => hook_stop(&root),
        Some("temp-left") => temp_left(&test_temp(&root)),
        Some(other) => usage_error(&format!("unknown task `{other}`")),
        None => usage_error("no task given"),
    }
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("xtask: {message}\n\n{USAGE}");
    ExitCode::from(2)
}

// A shared Cargo target can reuse an xtask built in another worktree.
// Start at the invocation directory, including when running from xtask/ itself.
fn repository_root() -> io::Result<PathBuf> {
    let cwd = env::current_dir()?;
    root_from(&cwd)
        .map(Path::to_path_buf)
        .ok_or_else(|| io::Error::other(format!("no ibcmd-rs root found from {}", cwd.display())))
}

fn root_from(start: &Path) -> Option<&Path> {
    for dir in start.ancestors() {
        if package_name(&dir.join("xtask/Cargo.toml")).as_deref() == Some("xtask")
            && package_name(&dir.join("Cargo.toml")).as_deref() == Some(ROOT_PACKAGE)
        {
            return Some(dir);
        }
        // Stop at a nested checkout or linked worktree.
        // Source archives have neither, so do not require Git for a match.
        if dir.join(".git").try_exists().ok()? {
            break;
        }
    }
    None
}

// ---------------------------------------------------------------- steps --

struct Step {
    name: String,
    program: String,
    args: Vec<String>,
    env: Vec<(&'static str, &'static str)>,
    /// The temporary directory the step runs with, if not the inherited one.
    temp: Option<PathBuf>,
    hint: Option<&'static str>,
    /// Why the step cannot run here. It is reported, never silently dropped.
    missing: Option<String>,
}

impl Step {
    fn new(name: impl Into<String>, program: &str, args: &[&str]) -> Self {
        Step {
            name: name.into(),
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            env: Vec::new(),
            temp: None,
            hint: None,
            missing: None,
        }
    }

    fn cargo(name: impl Into<String>, args: &[&str]) -> Self {
        let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
        Step::new(name, &cargo, args)
    }

    fn hint(mut self, hint: &'static str) -> Self {
        self.hint = Some(hint);
        self
    }

    fn env(mut self, key: &'static str, value: &'static str) -> Self {
        self.env.push((key, value));
        self
    }

    /// Runs the step with `TMPDIR`, `TEMP` and `TMP` set to `dir`.
    fn temp(mut self, dir: &Path) -> Self {
        self.temp = Some(dir.to_path_buf());
        self
    }

    fn needs_program(mut self) -> Self {
        if !available(&self.program) {
            self.missing = Some(format!("`{}` not found", self.program));
        }
        self
    }
}

fn available(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn format_step() -> Step {
    Step::cargo("format", &["fmt", "--all", "--check"]).hint("run `cargo fmt --all`")
}

/// The CI lint gate: the root package still carries clippy debt, so it is
/// compile-checked instead (`lint_steps`).
fn clippy_step() -> Step {
    Step::cargo(
        "clippy (workspace crates)",
        &[
            "clippy",
            "--locked",
            "--workspace",
            "--exclude",
            ROOT_PACKAGE,
            "--all-targets",
            "--message-format=short",
            "--",
            "-D",
            "warnings",
        ],
    )
}

fn lint_steps() -> Vec<Step> {
    vec![
        format_step(),
        clippy_step(),
        Step::cargo(
            "check (root package)",
            &[
                "check",
                "--locked",
                "-p",
                ROOT_PACKAGE,
                "--all-targets",
                "--no-default-features",
                "--message-format=short",
            ],
        ),
    ]
}

const CI_NOT_RUN: &str = "not run locally: the release build, native micro-corpus parity, \
     SBOM and release audit of the offline matrix (docs/release-criteria.md)";

fn ci_steps(root: &Path) -> Vec<Step> {
    let pwsh = |name: &str, script: &str, self_test: bool| {
        let mut args = vec!["-NoProfile", "-File", script, "-RepositoryRoot", "."];
        if self_test {
            args.push("-SelfTest");
        }
        Step::new(name, "pwsh", &args).needs_program()
    };
    let python = if cfg!(windows) { "python" } else { "python3" };

    let mut steps = vec![format_step()];
    steps.push(Step::new(
        "pinned fixtures validation",
        python,
        &["tools/coverage/fixture_paths.py"],
    ));
    steps.push(Step::new(
        "native coverage generator tests",
        python,
        &[
            "-m",
            "unittest",
            "discover",
            "-s",
            "tests/fixtures/1c-fixtures/tools/coverage",
            "-p",
            "test_*.py",
        ],
    ));
    steps.push(pwsh(
        "EDT corpus governance self-test",
        "tools/validate-edt-corpus.ps1",
        true,
    ));
    steps.push(pwsh(
        "EDT corpus governance",
        "tools/validate-edt-corpus.ps1",
        false,
    ));
    steps.push(pwsh(
        "physical-adapter policy",
        "tools/validate-physical-adapter-policy.ps1",
        false,
    ));
    steps.push(pwsh(
        "physical-adapter policy self-test",
        "tools/validate-physical-adapter-policy.ps1",
        true,
    ));
    steps.extend(openspec_steps(root));
    steps.push(clippy_step());
    for script in [
        "edt_oracle_test",
        "edt_warm_context_test",
        "edt_release_audit_test",
        "linux_abi_test",
        "test_issue_claim_bot",
        "test_ci_scope",
        "test_pr_round_trip_gate",
        "test_stdpicture_tools",
    ] {
        let path = format!("tests/scripts/{script}.py");
        steps.push(Step::new(format!("python {script}"), python, &[path.as_str()]).needs_program());
    }
    #[cfg(windows)]
    steps.push(
        Step::new(
            "strict SQL trace portable tests",
            python,
            &[
                "-m",
                "unittest",
                "discover",
                "-s",
                "scripts/apply-trace/tests",
                "-p",
                "test_*.py",
            ],
        )
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .temp(&test_temp(root))
        .needs_program(),
    );
    let provenance_fixtures = root.join("target/xtask-fixtures/observer-provenance");
    let provenance_fixtures = provenance_fixtures.to_string_lossy();
    steps.push(
        Step::new(
            "python form_observer_provenance_test",
            python,
            &[
                "tests/scripts/form_observer_provenance_test.py",
                provenance_fixtures.as_ref(),
            ],
        )
        .env("IBCMD_TEST_KEEP_FIXTURES", "1")
        .needs_program(),
    );
    steps.push(
        Step::new(
            "coverage generator tests",
            python,
            &[
                "-m",
                "unittest",
                "discover",
                "-s",
                "tools/coverage",
                "-p",
                "test_*.py",
            ],
        )
        .needs_program(),
    );
    let temp = test_temp(root);
    steps.push(
        Step::cargo(
            "test -p ibcmd-schema",
            &["test", "--locked", "-p", "ibcmd-schema"],
        )
        .temp(&temp),
    );
    steps.push(
        Step::cargo(
            "test (workspace crates)",
            &["test", "--locked", "--workspace", "--exclude", ROOT_PACKAGE],
        )
        .temp(&temp),
    );
    steps.push(
        Step::cargo(
            "test (root integration suites)",
            &[
                "test",
                "--locked",
                "-p",
                ROOT_PACKAGE,
                "--test",
                "*",
                "--no-default-features",
            ],
        )
        .temp(&temp),
    );
    steps.push(
        Step::cargo(
            "test (root library)",
            &[
                "test",
                "--locked",
                "-p",
                ROOT_PACKAGE,
                "--lib",
                "--no-default-features",
            ],
        )
        .temp(&temp),
    );
    for (name, filter) in [
        ("bounded Form field-map observation", "field_map_observer"),
        ("bounded Form query identity", "query_identity_observer"),
    ] {
        steps.push(
            Step::cargo(
                format!("test ({name})"),
                &[
                    "test",
                    "--locked",
                    "-p",
                    "ibcmd-dump",
                    "--lib",
                    filter,
                    "--no-default-features",
                ],
            )
            .env("IBCMD_TEST_KEEP_FIXTURES", "1")
            .temp(&temp),
        );
    }
    steps.push(
        Step::cargo(
            "test (shared Form observer schema)",
            &[
                "test",
                "--locked",
                "-p",
                "ibcmd-form-schema",
                "--lib",
                "form_observer_shared_schema_tests",
            ],
        )
        .temp(&temp),
    );
    let xtask =
        env::current_exe().map_or_else(|_| "xtask".to_owned(), |path| path.display().to_string());
    steps.push(
        Step::new("temporary directory left empty", &xtask, &["temp-left"])
            .hint("a test must remove what it creates: docs/testing.md, \"Temporary directories\""),
    );
    steps
}

/// The strict OpenSpec validations exactly as the merge workflow lists them,
/// so a change validated there is validated here without a second list.
fn openspec_steps(root: &Path) -> Vec<Step> {
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    let workflow = fs::read_to_string(root.join(MERGE_WORKFLOW)).unwrap_or_default();
    let mut steps = Vec::new();
    for line in workflow.lines() {
        let Some(start) = line.find("@fission-ai/openspec@") else {
            continue;
        };
        let package = line[start..].split_whitespace().next().unwrap_or_default();
        let Some(change) = line
            .split(" validate ")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
        else {
            continue;
        };
        steps.push(
            Step::new(
                format!("OpenSpec {change}"),
                npx,
                &[
                    "--yes",
                    package,
                    "validate",
                    change,
                    "--strict",
                    "--no-interactive",
                ],
            )
            .env("CI", "true")
            .env("OPENSPEC_TELEMETRY", "0")
            .env("NPM_CONFIG_AUDIT", "false")
            .env("NPM_CONFIG_FUND", "false")
            .needs_program(),
        );
    }
    if steps.is_empty() {
        let mut step = Step::new("OpenSpec", npx, &[]);
        step.missing = Some(format!("no OpenSpec validation found in {MERGE_WORKFLOW}"));
        steps.push(step);
    }
    steps
}

// --------------------------------------------------------------- runner --

struct Report {
    passed: usize,
    failed: Vec<String>,
    skipped: Vec<String>,
    not_run: usize,
    /// Failing step names with the tail of their logs, for hook feedback.
    feedback: String,
}

fn run_steps(root: &Path, steps: &[Step], keep_going: bool) -> Report {
    let log_dir = root.join("target").join("xtask");
    let _ = fs::create_dir_all(&log_dir);
    let mut report = Report {
        passed: 0,
        failed: Vec::new(),
        skipped: Vec::new(),
        not_run: 0,
        feedback: String::new(),
    };
    for step in steps {
        if !report.failed.is_empty() && !keep_going {
            report.not_run += 1;
            continue;
        }
        if let Some(reason) = &step.missing {
            eprintln!("SKIP {} ({reason}; CI still runs it)", step.name);
            report.skipped.push(step.name.clone());
            continue;
        }
        let log = log_dir.join(format!("{}.log", slug(&step.name)));
        let shown_log = log.strip_prefix(root).unwrap_or(&log).display().to_string();
        let started = Instant::now();
        let outcome = run_logged(root, step, &log);
        let seconds = started.elapsed().as_secs();
        match outcome {
            Ok(true) => {
                eprintln!("PASS {} ({seconds}s)", step.name);
                report.passed += 1;
            }
            Ok(false) => {
                let mut text = format!("FAIL {} ({seconds}s), full log: {shown_log}\n", step.name);
                for line in tail(&log) {
                    text.push_str("  | ");
                    text.push_str(&line);
                    text.push('\n');
                }
                if let Some(hint) = step.hint {
                    text.push_str(&format!("  hint: {hint}\n"));
                }
                eprint!("{text}");
                report.feedback.push_str(&text);
                report.failed.push(step.name.clone());
            }
            Err(error) => {
                let text = format!(
                    "FAIL {}: could not start `{}`: {error}\n",
                    step.name, step.program
                );
                eprint!("{text}");
                report.feedback.push_str(&text);
                report.failed.push(step.name.clone());
            }
        }
    }
    report
}

fn run_logged(root: &Path, step: &Step, log: &Path) -> io::Result<bool> {
    let mut out = fs::File::create(log)?;
    writeln!(out, "$ {} {}", step.program, step.args.join(" "))?;
    let err = out.try_clone()?;
    let mut command = Command::new(&step.program);
    command
        .args(&step.args)
        .envs(step.env.iter().copied())
        .env("CARGO_TERM_COLOR", "never");
    if let Some(temp) = &step.temp {
        for key in ["TMPDIR", "TEMP", "TMP"] {
            command.env(key, temp);
        }
    }
    let status = command
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .status()?;
    Ok(status.success())
}

/// The temporary directory (`TMPDIR`, `TEMP`, `TMP`) of the test steps of
/// `ci`, emptied before them and checked after them, as the offline matrix
/// checks its own (docs/testing.md, "Temporary directories"). It is one per
/// worktree, and it sits in the system temporary directory rather than under
/// `target/` because a Unix socket path the tests bind there must stay
/// shorter than about 100 bytes.
fn test_temp(root: &Path) -> PathBuf {
    let mut hasher = DefaultHasher::new();
    root.hash(&mut hasher);
    env::temp_dir().join(format!("ibcmd-ci-{:08x}", hasher.finish() as u32))
}

/// The `temp-left` task: fails when `dir` holds anything but the names kept
/// on purpose, and removes `dir` when it does not.
fn temp_left(dir: &Path) -> ExitCode {
    let left = match left_in(dir) {
        Ok(left) => left,
        Err(error) => {
            println!("cannot list {}: {error}", dir.display());
            return ExitCode::FAILURE;
        }
    };
    for name in &left {
        println!("left in {}: {name}", dir.display());
    }
    if left.is_empty() {
        println!("{} holds nothing unexpected", dir.display());
        let _ = fs::remove_dir_all(dir);
        ExitCode::SUCCESS
    } else {
        println!("{} entries left by the test steps", left.len());
        ExitCode::FAILURE
    }
}

/// The names in `dir` but those of [`KEPT_TEMP`] and an empty
/// [`SHARED_SCRATCH_PARENT`], sorted.
fn left_in(dir: &Path) -> io::Result<Vec<String>> {
    let mut left = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kept = KEPT_TEMP.contains(&name.as_str())
            || (name == SHARED_SCRATCH_PARENT
                && fs::read_dir(entry.path()).is_ok_and(|mut inner| inner.next().is_none()));
        if !kept {
            left.push(name);
        }
    }
    left.sort();
    Ok(left)
}

fn tail(log: &Path) -> Vec<String> {
    let bytes = fs::read(log).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(TAIL_LINES);
    lines[start..]
        .iter()
        .map(|line| (*line).to_owned())
        .collect()
}

fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

fn finish(report: Report, task: &str, footnote: &str) -> ExitCode {
    let mut summary = format!("{task}: {} passed", report.passed);
    if !report.failed.is_empty() {
        summary.push_str(&format!(
            ", {} FAILED ({})",
            report.failed.len(),
            report.failed.join(", ")
        ));
    }
    if report.not_run > 0 {
        summary.push_str(&format!(
            ", {} not run after the failure (--keep-going runs them)",
            report.not_run
        ));
    }
    if !report.skipped.is_empty() {
        summary.push_str(&format!(
            ", {} SKIPPED ({})",
            report.skipped.len(),
            report.skipped.join(", ")
        ));
    }
    eprintln!("{summary}");
    if !footnote.is_empty() {
        eprintln!("{footnote}");
    }
    if report.failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

// ------------------------------------------------------- changed files --

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(["-c", "core.quotepath=off"])
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("git: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

fn merge_base(root: &Path, base: Option<&str>) -> Result<String, String> {
    if let Some(base) = base {
        return Ok(base.to_owned());
    }
    git(root, &["merge-base", "HEAD", "origin/master"])
        .or_else(|_| git(root, &["merge-base", "HEAD", "master"]))
        .map(|sha| sha.trim().to_owned())
}

/// Committed, staged, unstaged and untracked paths that differ from `base`.
fn changed_files(root: &Path, base: &str) -> Result<Vec<String>, String> {
    let mut files = BTreeSet::new();
    for listing in [
        git(root, &["diff", "--name-only", base])?,
        git(root, &["ls-files", "--others", "--exclude-standard"])?,
    ] {
        files.extend(
            listing
                .lines()
                .filter(|line| !line.is_empty())
                .map(str::to_owned),
        );
    }
    Ok(files.into_iter().collect())
}

#[derive(Default)]
struct Affected {
    packages: BTreeSet<String>,
    root_suites: BTreeSet<String>,
    /// The root package's `[[test]]` targets; any other suite is a module of
    /// [`ROOT_INTEGRATION`].
    root_targets: BTreeSet<String>,
    notes: BTreeSet<&'static str>,
}

fn affected(root: &Path, files: &[String]) -> Affected {
    let mut affected = Affected {
        root_targets: test_targets(&root.join("Cargo.toml")),
        ..Affected::default()
    };
    for file in files {
        let parts: Vec<&str> = file.split('/').collect();
        match parts.as_slice() {
            ["crates", dir, ..] => {
                if let Some(name) = package_name(&root.join("crates").join(dir).join("Cargo.toml"))
                {
                    affected.packages.insert(name);
                }
            }
            ["tests", "scripts", ..] => {
                affected.notes.insert(NOTE_GATES);
            }
            ["tests", suite] if suite.ends_with(".rs") && root.join(file).is_file() => {
                affected
                    .root_suites
                    .insert(suite.trim_end_matches(".rs").to_owned());
            }
            ["tests", ..] => {
                affected.notes.insert(NOTE_SHARED_TESTS);
            }
            ["src", ..] => {
                affected.notes.insert(NOTE_ROOT_SRC);
            }
            ["Cargo.toml" | "Cargo.lock"] | [".github" | "tools" | "scripts" | "openspec", ..] => {
                affected.notes.insert(NOTE_GATES);
            }
            _ => {}
        }
    }
    for package in &affected.packages {
        match root_depends_on(root, package) {
            Ok(false) => {}
            Ok(true) => {
                affected.notes.insert(NOTE_ROOT_DEPENDENCY);
                break;
            }
            Err(error) => {
                eprintln!("xtask: {error}");
                affected.notes.insert(NOTE_DEPENDENCIES_UNAVAILABLE);
                affected.notes.insert(NOTE_ROOT_DEPENDENCY);
                break;
            }
        }
    }
    affected
}

/// Let Cargo resolve aliases, transitive, optional and platform-specific
/// edges. Offline/locked lookup never downloads sources or edits the lockfile;
/// an incomplete local cache must produce guidance rather than hide consumers.
fn root_depends_on(root: &Path, package: &str) -> Result<bool, String> {
    let output = Command::new("cargo")
        .args([
            "tree",
            "--locked",
            "--offline",
            "--workspace",
            "--all-features",
            "--target",
            "all",
            "--invert",
            package,
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("cargo tree --invert {package}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo tree --invert {package}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|line| line.split_whitespace().next() == Some(ROOT_PACKAGE)))
}

fn affected_test_steps(affected: &Affected) -> Vec<Step> {
    let mut steps = Vec::new();
    for package in &affected.packages {
        steps.push(Step::cargo(
            format!("test -p {package}"),
            &["test", "--locked", "-p", package],
        ));
    }
    let (targets, modules): (Vec<_>, Vec<_>) = affected
        .root_suites
        .iter()
        .partition(|suite| affected.root_targets.contains(*suite));
    let whole_integration = targets.iter().any(|suite| *suite == ROOT_INTEGRATION);
    for suite in targets {
        steps.push(Step::cargo(
            format!("test --test {suite}"),
            &[
                "test",
                "--locked",
                "-p",
                ROOT_PACKAGE,
                "--test",
                suite,
                "--no-default-features",
            ],
        ));
    }
    if !modules.is_empty() && !whole_integration {
        // libtest filters match substrings: `x::` also runs a suite named
        // `<prefix>_x`, more tests rather than fewer.
        let filters: Vec<String> = modules.iter().map(|suite| format!("{suite}::")).collect();
        let mut args = vec![
            "test",
            "--locked",
            "-p",
            ROOT_PACKAGE,
            "--test",
            ROOT_INTEGRATION,
            "--no-default-features",
            "--",
        ];
        args.extend(filters.iter().map(String::as_str));
        steps.push(Step::cargo(
            format!("test --test {ROOT_INTEGRATION} {}", filters.join(" ")),
            &args,
        ));
    }
    steps
}

/// The `name` of every `[[test]]` table of a manifest, by the same line scan
/// as [`manifest_value`].
fn test_targets(manifest: &Path) -> BTreeSet<String> {
    let text = fs::read_to_string(manifest).unwrap_or_default();
    let mut targets = BTreeSet::new();
    let mut in_test = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_test = line == "[[test]]";
        } else if in_test
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == "name"
        {
            targets.insert(value.trim().trim_matches('"').to_owned());
        }
    }
    targets
}

/// The `name` of the `[package]` table; a line scan is enough for this
/// repository's manifests and keeps xtask free of dependencies.
fn package_name(manifest: &Path) -> Option<String> {
    manifest_value(manifest, "name")
}

fn manifest_value(manifest: &Path, key: &str) -> Option<String> {
    let text = fs::read_to_string(manifest).ok()?;
    let mut in_package = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            return Some(value.trim().trim_matches('"').to_owned());
        }
    }
    None
}

fn print_affected(root: &Path, base: Option<&str>) -> ExitCode {
    let changed = merge_base(root, base)
        .and_then(|base| changed_files(root, &base).map(|files| (base, files)));
    let (base, files) = match changed {
        Ok(changed) => changed,
        Err(error) => {
            eprintln!("xtask: {error}");
            return ExitCode::FAILURE;
        }
    };
    let affected = affected(root, &files);
    println!("# {} files changed since {}", files.len(), short(&base));
    for step in affected_test_steps(&affected) {
        println!("cargo {}", step.args.join(" "));
    }
    for note in &affected.notes {
        println!("# {note}");
    }
    ExitCode::SUCCESS
}

fn short(rev: &str) -> &str {
    if rev.len() == 40 { &rev[..10] } else { rev }
}

// ---------------------------------------------------------------- tasks --

fn check(root: &Path, base: Option<&str>, keep_going: bool) -> ExitCode {
    let mut steps = lint_steps();
    let mut notes = BTreeSet::new();
    match merge_base(root, base).and_then(|base| changed_files(root, &base)) {
        Ok(files) => {
            let affected = affected(root, &files);
            steps.extend(affected_test_steps(&affected));
            notes = affected.notes;
        }
        Err(error) => {
            eprintln!("xtask: changed files unknown ({error}); running the lint steps only")
        }
    }
    let report = run_steps(root, &steps, keep_going);
    let footnote: Vec<String> = notes.iter().map(|note| format!("next: {note}")).collect();
    finish(report, "check", &footnote.join("\n"))
}

/// PostToolUse: format the edited Rust file in place. Exit 2 hands a rustfmt
/// parse error back to the agent; anything else passes silently.
fn hook_rustfmt(root: &Path) -> ExitCode {
    let payload = read_stdin();
    let Some(file) = json_string(&payload, "file_path") else {
        return ExitCode::SUCCESS;
    };
    let Ok(path) = fs::canonicalize(&file) else {
        return ExitCode::SUCCESS;
    };
    let inside = fs::canonicalize(root).is_ok_and(|root| path.starts_with(root));
    let vendored = path.components().any(|part| part.as_os_str() == "vendor");
    if !inside || vendored || path.extension().is_none_or(|ext| ext != "rs") {
        return ExitCode::SUCCESS;
    }
    let edition = path
        .ancestors()
        .skip(1)
        .map(|dir| dir.join("Cargo.toml"))
        .find(|manifest| manifest.is_file())
        .and_then(|manifest| manifest_value(&manifest, "edition"))
        .unwrap_or_else(|| "2024".to_owned());
    match Command::new("rustfmt")
        .args(["--edition", &edition])
        .arg(&path)
        .output()
    {
        Ok(output) if !output.status.success() => {
            eprintln!(
                "rustfmt could not format {file}:\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            ExitCode::from(2)
        }
        // Formatted, or no rustfmt here; the format check of `check` still applies.
        _ => ExitCode::SUCCESS,
    }
}

/// Stop: when Rust sources differ from the base, run the lint steps of
/// `check` before the agent may finish. Exit 2 returns the failures to it.
/// A passing state is remembered so an unchanged tree is not linted twice,
/// and a repeated stop on the same failing state is let through so the
/// agent can explain instead of looping.
fn hook_stop(root: &Path) -> ExitCode {
    let payload = read_stdin();
    let retry = json_bool(&payload, "stop_hook_active").unwrap_or(false);
    let Ok(base) = merge_base(root, None) else {
        return ExitCode::SUCCESS;
    };
    let Some(state) = rust_state(root, &base) else {
        return ExitCode::SUCCESS;
    };
    let state_dir = root.join("target").join("xtask");
    let passed = state_dir.join("stop-passed");
    let failed = state_dir.join("stop-failed");
    let seen = |path: &Path| fs::read_to_string(path).is_ok_and(|saved| saved == state);
    if seen(&passed) || (retry && seen(&failed)) {
        return ExitCode::SUCCESS;
    }
    let report = run_steps(root, &lint_steps(), false);
    let _ = fs::create_dir_all(&state_dir);
    if report.failed.is_empty() {
        let _ = fs::write(&passed, &state);
        return ExitCode::SUCCESS;
    }
    let _ = fs::write(&failed, &state);
    eprintln!(
        "cargo xtask check found problems in your change:\n{}\
         Fix them before finishing. A failure counts as pre-existing only after you \
         reproduce it on {} and say so.",
        report.feedback,
        short(&base)
    );
    ExitCode::from(2)
}

/// A fingerprint of the Rust sources and manifests that differ from `base`,
/// or `None` when there are none.
fn rust_state(root: &Path, base: &str) -> Option<String> {
    let relevant =
        |file: &str| file.ends_with(".rs") || file.ends_with("Cargo.toml") || file == "Cargo.lock";
    let files: Vec<String> = changed_files(root, base)
        .ok()?
        .into_iter()
        .filter(|file| relevant(file))
        .collect();
    if files.is_empty() {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    for file in &files {
        file.hash(&mut hasher);
        fs::read(root.join(file))
            .unwrap_or_default()
            .hash(&mut hasher);
    }
    Some(format!("{base} {:016x}", hasher.finish()))
}

// ------------------------------------------------------- hook payloads --

fn read_stdin() -> String {
    let mut payload = String::new();
    let _ = io::stdin().read_to_string(&mut payload);
    payload
}

/// The first string value of `key` in a JSON document. Hook payloads are
/// small and flat enough that this avoids a JSON dependency.
fn json_string(json: &str, key: &str) -> Option<String> {
    let rest = json_value_start(json, key)?.strip_prefix('"')?;
    let mut value = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(value),
            '\\' => match chars.next()? {
                'n' => value.push('\n'),
                't' => value.push('\t'),
                'r' => value.push('\r'),
                'b' => value.push('\u{8}'),
                'f' => value.push('\u{c}'),
                'u' => {
                    let code: String = chars.by_ref().take(4).collect();
                    value.push(char::from_u32(u32::from_str_radix(&code, 16).ok()?)?);
                }
                other => value.push(other),
            },
            c => value.push(c),
        }
    }
    None
}

fn json_bool(json: &str, key: &str) -> Option<bool> {
    let rest = json_value_start(json, key)?;
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn json_value_start<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let quoted = format!("\"{key}\"");
    let after = &json[json.find(&quoted)? + quoted.len()..];
    Some(after.trim_start().strip_prefix(':')?.trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct DependencyWorkspace(PathBuf);

    impl DependencyWorkspace {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = env::temp_dir().join(format!(
                "ibcmd-xtask-dependencies-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let workspace = Self(root);
            let root = &workspace.0;
            fs::create_dir_all(root.join("src")).unwrap();
            fs::write(root.join("src/lib.rs"), "").unwrap();
            fs::write(
                root.join("Cargo.toml"),
                r#"[package]
name = "ibcmd-rs"
version = "0.0.0"
edition = "2024"
[workspace]
members = ["crates/*"]
resolver = "3"
[dependencies]
renamed = { package = "direct", path = "crates/direct" }
optional = { path = "crates/optional", optional = true }
[build-dependencies]
builder = { path = "crates/builder" }
[dev-dependencies]
development = { path = "crates/development" }
[target.'cfg(target_os = "none")'.dependencies]
targeted = { path = "crates/targeted" }
"#,
            )
            .unwrap();
            for name in [
                "direct",
                "leaf",
                "optional",
                "builder",
                "development",
                "targeted",
                "unrelated",
            ] {
                let path = root.join("crates").join(name);
                fs::create_dir_all(path.join("src")).unwrap();
                fs::write(path.join("src/lib.rs"), "").unwrap();
                let dependencies = if name == "direct" {
                    "[dependencies]\nleaf = { path = \"../leaf\" }\n"
                } else {
                    ""
                };
                fs::write(
                    path.join("Cargo.toml"),
                    format!(
                        "[package]\nname = \"{name}\"\nversion = \"0.0.0\"\nedition = \"2024\"\n{dependencies}"
                    ),
                )
                .unwrap();
            }
            let output = Command::new("cargo")
                .args(["generate-lockfile", "--offline"])
                .current_dir(root)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
            workspace
        }
    }

    impl Drop for DependencyWorkspace {
        fn drop(&mut self) {
            if env::var("IBCMD_TEST_KEEP_FIXTURES").as_deref() != Ok("1") && self.0.exists() {
                fs::remove_dir_all(&self.0).unwrap();
            }
        }
    }

    #[test]
    fn changed_dependencies_recommend_root_tests() {
        let workspace = DependencyWorkspace::new();
        let lockfile = fs::read(workspace.0.join("Cargo.lock")).unwrap();
        for package in [
            "direct",
            "leaf",
            "optional",
            "builder",
            "development",
            "targeted",
        ] {
            let affected = affected(&workspace.0, &[format!("crates/{package}/src/lib.rs")]);
            let guidance = affected
                .notes
                .iter()
                .copied()
                .collect::<Vec<_>>()
                .join("\n");
            assert!(guidance.contains("--lib"), "{package}: {guidance}");
            assert!(guidance.contains("--test"), "{package}: {guidance}");
            assert!(
                guidance.contains("--test integration <suite>::"),
                "{package}: {guidance}"
            );
            assert!(guidance.contains("cargo xtask ci"), "{package}: {guidance}");
            assert!(!guidance.contains("unavailable"), "{package}: {guidance}");
            assert_eq!(affected.packages, BTreeSet::from([package.to_owned()]));
        }
        assert_eq!(fs::read(workspace.0.join("Cargo.lock")).unwrap(), lockfile);
    }

    #[test]
    fn unrelated_changes_do_not_recommend_root_tests() {
        let workspace = DependencyWorkspace::new();
        let result = affected(&workspace.0, &["crates/unrelated/src/lib.rs".into()]);
        assert!(result.notes.is_empty());
        assert_eq!(result.packages, BTreeSet::from(["unrelated".into()]));
        assert!(
            affected(&workspace.0, &["README.md".into()])
                .notes
                .is_empty()
        );
    }

    #[test]
    fn missing_dependency_graph_recommends_conservative_root_tests() {
        let workspace = DependencyWorkspace::new();
        fs::write(workspace.0.join("crates/leaf/Cargo.toml"), "invalid TOML").unwrap();
        let affected = affected(&workspace.0, &["crates/direct/src/lib.rs".into()]);
        let guidance = affected
            .notes
            .iter()
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        assert!(guidance.contains("--lib"), "{guidance}");
        assert!(guidance.contains("--test"), "{guidance}");
        assert!(guidance.contains("unavailable"), "{guidance}");
    }

    #[test]
    fn repeated_dependency_changes_emit_one_root_hint() {
        let workspace = DependencyWorkspace::new();
        let affected = affected(
            &workspace.0,
            &[
                "crates/direct/src/lib.rs".into(),
                "crates/direct/src/other.rs".into(),
                "crates/leaf/src/lib.rs".into(),
            ],
        );
        assert_eq!(
            affected
                .notes
                .iter()
                .filter(|note| note.contains("--lib"))
                .count(),
            1
        );
        assert_eq!(affected_test_steps(&affected).len(), 2);
    }

    /// Removes the directory with the test, also when it fails.
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn root_follows_the_invocation_and_stops_at_a_nested_worktree() {
        let path = env::temp_dir().join(format!("xtask-roots-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let tmp = Scratch(path);
        for name in ["a", "b"] {
            let root = tmp.0.join(name);
            fs::create_dir_all(root.join("xtask/src")).unwrap();
            fs::write(root.join("Cargo.toml"), "[package]\nname = \"ibcmd-rs\"\n").unwrap();
            fs::write(
                root.join("xtask/Cargo.toml"),
                "[package]\nname = \"xtask\"\n",
            )
            .unwrap();
            if name == "b" {
                fs::write(root.join(".git"), "gitdir: elsewhere").unwrap();
            }
            assert_eq!(root_from(&root), Some(root.as_path()));
            assert_eq!(root_from(&root.join("xtask/src")), Some(root.as_path()));

            let nested = root.join("other");
            fs::create_dir(&nested).unwrap();
            fs::write(nested.join(".git"), "gitdir: elsewhere").unwrap();
            assert_eq!(root_from(&nested), None);
        }
    }

    #[test]
    fn temp_left_allows_only_the_names_kept_on_purpose() {
        let dir = Scratch(env::temp_dir().join(format!("xtask-temp-left-{}", std::process::id())));
        let _ = fs::remove_dir_all(&dir.0);
        for kept in KEPT_TEMP {
            fs::create_dir_all(dir.0.join(kept).join("rows")).unwrap();
        }
        fs::create_dir(dir.0.join(SHARED_SCRATCH_PARENT)).unwrap();
        assert!(left_in(&dir.0).unwrap().is_empty());
        fs::write(dir.0.join(SHARED_SCRATCH_PARENT).join("stale"), b"").unwrap();
        fs::write(dir.0.join("mcp-export-completeness-1"), b"").unwrap();
        assert_eq!(
            left_in(&dir.0).unwrap(),
            [SHARED_SCRATCH_PARENT, "mcp-export-completeness-1"]
        );
    }

    #[test]
    fn ci_observer_steps_share_short_temp_and_keep_bounded_retention() {
        let root = repository_root().unwrap();
        let steps = ci_steps(&root);
        for name in [
            "test -p ibcmd-schema",
            "test (workspace crates)",
            "test (root integration suites)",
            "test (root library)",
            "test (bounded Form field-map observation)",
            "test (bounded Form query identity)",
            "test (shared Form observer schema)",
        ] {
            let step = steps.iter().find(|step| step.name == name).unwrap();
            assert_eq!(step.temp.as_ref(), Some(&test_temp(&root)), "{name}");
            if name.starts_with("test (bounded Form") {
                assert!(step.env.contains(&("IBCMD_TEST_KEEP_FIXTURES", "1")));
                assert!(
                    step.args
                        .windows(2)
                        .any(|pair| pair == ["-p", "ibcmd-dump"])
                );
            }
        }
        #[cfg(windows)]
        {
            let trace = steps
                .iter()
                .find(|step| step.name == "strict SQL trace portable tests")
                .unwrap();
            assert_eq!(trace.temp.as_ref(), Some(&test_temp(&root)));
        }
        assert_eq!(steps.last().unwrap().name, "temporary directory left empty");
    }

    #[test]
    fn reads_hook_payload_fields() {
        let payload = r#"{"tool_name":"Edit","tool_input":{"file_path":"C:\\src\\\u0444.rs"},"stop_hook_active": true}"#;
        assert_eq!(
            json_string(payload, "file_path").as_deref(),
            Some("C:\\src\\ф.rs")
        );
        assert_eq!(json_bool(payload, "stop_hook_active"), Some(true));
        assert_eq!(json_string(payload, "missing"), None);
    }

    #[test]
    fn maps_changed_files_to_test_targets() {
        let root = repository_root().unwrap();
        let files: Vec<String> = [
            "crates/ibcmd-filedb/src/lib.rs",
            "tests/file_infobase.rs",
            "tests/fixtures/file-infobase/x",
            "src/main.rs",
            "Cargo.lock",
            "README.md",
        ]
        .map(str::to_owned)
        .to_vec();
        let affected = affected(&root, &files);
        assert_eq!(
            affected.packages.iter().collect::<Vec<_>>(),
            ["ibcmd-filedb"]
        );
        assert_eq!(
            affected.root_suites.iter().collect::<Vec<_>>(),
            ["file_infobase"]
        );
        assert_eq!(
            affected_test_steps(&affected)
                .iter()
                .map(|step| step.name.as_str())
                .collect::<Vec<_>>(),
            [
                "test -p ibcmd-filedb",
                "test --test integration file_infobase::"
            ]
        );
        assert!(affected.notes.contains(NOTE_ROOT_SRC));
        assert!(affected.notes.contains(NOTE_SHARED_TESTS));
        assert!(affected.notes.contains(NOTE_GATES));
    }

    #[test]
    fn maps_root_suites_to_their_test_targets() {
        let root = repository_root().unwrap();
        let names = |files: &[&str]| {
            let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
            affected_test_steps(&affected(&root, &files))
                .into_iter()
                .map(|step| step.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&[
                "tests/xml_profiles.rs",
                "tests/editor_server.rs",
                "tests/cf_export.rs"
            ]),
            [
                "test --test editor_server",
                "test --test integration cf_export:: xml_profiles::"
            ]
        );
        assert_eq!(
            names(&["tests/integration.rs", "tests/cf_export.rs"]),
            ["test --test integration"]
        );
    }

    #[test]
    fn mirrors_the_merge_workflow_openspec_list() {
        let steps = openspec_steps(&repository_root().unwrap());
        assert!(
            steps
                .iter()
                .any(|step| step.name == "OpenSpec build-offline-converter")
        );
        assert!(steps.iter().any(|step| {
            step.name == "OpenSpec replace-native-configuration-operations"
        }));
        assert!(
            steps
                .iter()
                .all(|step| step.args.contains(&"--strict".to_owned()))
        );
    }

    #[test]
    fn slugs_are_file_names() {
        assert_eq!(slug("clippy (workspace crates)"), "clippy-workspace-crates");
    }
}
