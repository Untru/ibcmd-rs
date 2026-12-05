---
name: native-parity
description: Compare ibcmd-rs output with native 1C ibcmd (and EDT) and turn the result into committed, clean-room evidence. Use when a change alters export, import, apply or cf output, when a comparison with native output fails, or when an issue's acceptance asks for a measurement.
compatibility: Needs immutable historical native evidence and disposable infobase copies; full SQL Server runs also need PowerShell. Installed platform executables are not needed for source I/O.
---

# Native parity and evidence

Native `ibcmd` output is the oracle. A difference is a hypothesis about a
rule until a general cause (schema, EDT writer rule, raw-profile cluster) is
shown; it is never fixed per object.

The current source-I/O policy requires **ibcmd-rs only**, including lab
scripts, partial operations, configuration/extension sources and CI.
Use previously captured native XML, CF and staged/applied snapshots as
read-only reference evidence. Do not launch native ibcmd, Designer, EDT CLI
or a fallback wrapper for a source load/export. If a necessary native
reference was not previously captured, record the missing observation and
measure the candidate's own cycle without labelling it new native parity.

## 1. Build and record

```text
cargo build --locked --profile iter                             # product commands
cargo build --locked --profile iter --features platform-oracle  # read-only comparison commands (source-diff); not dump-sources
git rev-parse HEAD; sha256sum target/iter/ibcmd-rs
```

Before a long run, check that the binary you start is the one you just built.

## 2. Inputs

- Disposable copies only; commands that write to an infobase never touch
  anything else.
- Preserve the historical native manifest, binary identity, locale, source
  and database hashes. Never regenerate it using a platform source command.
- Verify the real candidate executable (`build-info` reports package
  `ibcmd-rs`, expected commit and `dirty: false`; record its SHA-256).
  Keep each candidate's `--data=<dir>` and disposable base separate, and
  match the reference's recorded `LANG`.

## 3. Run and compare

Every difference that survives classification becomes a coverage variant
before anyone fixes it (skill `coverage-case`).

Write the candidate result into a new directory that is never reused and
compare against the frozen reference (`diff -r`, or read-only `source-diff`). Full
SQL Server runs follow `docs/parity-protocol.md`: immutable run directories
and `parity-manifest.json`. Before a full run, collect every refusal with the
diagnostic mode, cluster them by raw profile and fix them in batches; one
full run per next blocker is too slow.

## 4. What goes into the repository

- Evidence: `openspec/changes/<change>/evidence/<topic>-<yyyymmdd>.md` with
  the commands, platform and ibcmd-rs versions (commit, binary hash), counts
  and tree hashes. Never the trees themselves.
- Fixtures: clean-room (made from an empty or synthetic configuration),
  minimal, under `tests/fixtures/<area>/`; malformed CF inputs as `.hex`
  under `tests/fixtures/malformed/cf/`, asserted by `tests/cf_corruption.rs`.
- Never: private `.cf`/`.1CD` files, full native trees, raw `.0` blobs,
  application XML/BSL or GUID material, client paths, credentials
  (`IBCMD_DB_PSW` stays in the environment).

The README "Проверено" column and progress percentages change only from a
completed immutable run.
