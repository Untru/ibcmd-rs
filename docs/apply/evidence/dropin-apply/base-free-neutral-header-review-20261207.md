# #745 / #415 — exact retained neutral header and strict comparison correction

Reviewed PR head `9436c8cd0f7fca3c569666e6bfade499ee4cff9a`, merge base
`ed5ef0225f5913fc9584e8c7029044a01b528c10`. Correction branch starts from
master `adcd77c48a05a38a6a132359c6d555f51f5afec6`, with the exact PR head
merged (merge `29f102c098d9ffc30037f5acf4644e8cb5a1893c`). The changes
retain original contribution ancestry. No native source I/O, real SQL
connection, dependency or vendor change was made during this review.
The strict diagnostic correction is `d90d2460b8f2afc1132434f7543a3da162f58321`;
the neutral header correction is `a03c42885ea1c0b6616ff6e6120ad4879a0045de`;
the final tested code head is `3249e83cddf7affc320692764b343d24b7569a36`.
Final root unit harness SHA-256:
`2e23962e15633ceccbabfb87b896946cd138086356de2722dd6fe093460182e1`.

## Neutral row custody

The original neutral root/flowchart logic compared the name case-insensitively
and read only name, size and payload. It copied the whole retained row, but
the existing `base_free_stage_identity` computes the intended stage with
attributes zero and the compiler's exact name. A neutral body with nonzero
attributes could therefore be accepted and committed with a false receipt.

The failing-first root test uses the actual `retain_row` with a typed direct
SQL client probe (every SQL write and server JSON call would fail). The probe
returns an equivalent raw-deflate row; the first positive control checks
the exact prepared `StageIdentity`, then nonzero attributes must refuse.
On the unchanged candidate it failed with `unsupported retained name/header
was admitted: root` (1 test, 0 passed). No live database was accessed.

The correction reads the actual retained attribute header through the
existing direct prepared client. It admits only zero and exact canonical
name when retaining an equivalent root/flowchart, refuses nonzero/NULL
headers and case substitutions before writing stage material, and leaves
the unretained compilation route unchanged. The full original source and
stage remain protected by `ImportSnapshot`. The held neutral guard repeats
zero attributes and binary name bytes/length, payload, size, parts and alias
checks before `DELETE FROM dbo.ConfigSave`. Before the inner COMMIT the
new postimage check compares **all seven** copied columns in both directions
against the held source, and independently demands each actual retained
ConfigSave row's canonical name and zero attributes; the outer prepared
payload check still runs before its commit. The original flowchart counter
and bounded-complete-DEFLATE tests still pass, and non-retaining base-free
SQL does not read Config.

## Strict comparison diagnostic

The former `--exact-summary` used an `EXCEPT` set difference but accepted
both zero differences even when physical row totals differed. `EXCEPT` can
hide repeated identical rows. The new compact PowerShell test replaces only
the SQL reader in a temporary copy of the actual diagnostic script with a
synthetic reader, and executes the real CLI flow and exit checks. RED:
`unequal-count: expected exit 1, got 0`. The correction requires unique
non-null exact `(FileName,PartNo)` keys (binary name and byte length, both
twins), complete consistent count receipts and equal total row counts. The
ordinary non-strict diagnostics remain unchanged. GREEN: all four synthetic
controls passed (equal; different count despite zero set difference; duplicate
physical key; distinct row). This is not a live SQL measurement.

## Verification

All local builds were Rust 1.95.0, `--locked --offline`, jobs=3, debug=0,
incremental=0. Focused verification at the corrected branch:

| Command | Result |
|---|---|
| `cargo test -p ibcmd-rs --lib mssql::empty_stage:: --no-default-features -- --test-threads=1` | 8/8 PASS |
| `cargo test -p ibcmd-rs --lib mssql::import_guard::tests --no-default-features` | 4/4 PASS |
| `cargo test -p ibcmd-sql --lib mssql_import::` | 5/5 PASS |
| `cargo test -p ibcmd-restructure --lib apply_schema_tests` | 1/1 PASS |
| `pwsh -NoLogo -NoProfile -File scripts/restructure-lab/test_compare_config_exact.ps1` | 4/4 PASS |
| `python -m unittest discover -s scripts/restructure-lab/s1k -p test_check8.py` | 2/2 PASS (bytecode disabled) |
| `cargo fmt --all --check`; `git diff --check`; physical-adapter policy guard | PASS |
| `cargo xtask affected` | identified restructure/restructure-engine, root and full integrated CI |

The latest remote candidate reported seven applicable successful hosted
checks; the legacy root and full offline matrix checks were skipped. Full
integrated `cargo xtask ci` and fresh review remain required on the precise
combined head before merge, not asserted by this narrow correction. The
author's #415 measurements on BSP 3.1.7.343/8.5.1.1529 and 3.1.11.309/
8.3.27.2342 are preserved with their diagnostic and common-stage boundaries;
the original separate full b1/c1 import/apply 4/7/8 acceptance remains open.
This is `Refs #415`, not closure of that issue.

## Immediate cleanup

Every run used a separate owned runner directory under
`F:\ibcmd-745-neutral-header-review-fix`. No database, backup, source
export, submodule checkout or application data was created. Each runner was
checked empty and removed/verified absent after its terminal result. There
was one dedicated target for an immediate RED/GREEN and adjacent gate only.

| Runner | Scratch B removed | Free before C/E/F (B) | Free after C/E/F (B) |
|---|---:|---|---|
| `run-red` | 0 | 30730756096 / 270679195648 / 244316110848 | 30501371904 / 270677815296 / 242820751360 |
| `run-compare-red` | 3628 + empty root | 30533836800 / 270678663168 / 241934356480 | 30515175424 / 270678663168 / 241934290944 |
| `run-compare-green` | 4759 + empty root | 30500257792 / 270678544384 / 241934655488 | 30537265152 / 270678634496 / 241934655488 |
| `run-green` | 0 | 30534316032 / 270678343680 / 240522346496 | 30488928256 / 270677688320 / 240263745536 |
| `run-focused-1` | 0 | 30541488128 / 270678171648 / 239755497472 | 30540918784 / 270678171648 / 239608860672 |
| `run-focused-2` | 0 | 30540918784 / 270678171648 / 239608860672 | 30520877056 / 270678171648 / 239499079680 |
| `run-focused-3` | 0 | 30520877056 / 270678171648 / 239499079680 | 30502150144 / 270678171648 / 239499079680 |
| `run-focused-4` | 0 | 30502215680 / 270678171648 / 239499079680 | 30539231232 / 270678056960 / 239496523776 |
| `run-python` | 0 | 30539608064 / 270678171648 / 239514411008 | 30539628544 / 270678171648 / 239510495232 |
| `run-guards` | 0 | 30539997184 / 270678171648 / 239496499200 | 30546944000 / 270678171648 / 239496265728 |
| `run-final-header` | 0 | 30512222208 / 270739611648 / 236237492224 | 30509203456 / 270740500480 / 234359570432 |

The 3,628/4,759-byte temporary script children were
`ibcmd-compare-exact-793238c1aea94b1aa48d02ecb0f2bea7` and
`ibcmd-compare-exact-9f80dce6e56e4f858c2f0b518a956884`, both absent before
their parent removal. Concurrent jobs cause variations in free-space
counters; they do not represent only this task's allocation. No C/F reserve
was approached.

After the last test, the unique owned target was checked to have no reparse
descendants and no matching active process. `cargo clean --target-dir
F:\ibcmd-745-neutral-header-review-fix\target` removed all 2,745 files
(1,813,548,435 B); target and runner roots were verified absent. Free C/E/F
bytes before cleanup: 30,514,356,224 / 270,739,537,920 / 233,258,463,232;
after: 30,457,434,112 / 270,739,537,920 / 234,572,759,040. The clean owned
worktree is retired after committing this report; only the Git branch and
compact committed source/evidence remain.
