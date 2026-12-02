# Own create/stage/apply orchestration

The former `infobase create --apply` refusal is reproduced by a permanent
CLI regression. Creation can now hand its staged configuration to the same
own File/PostgreSQL/MSSQL executor as the separate apply command. The created
target and initialized storage profile are reused; no backup acknowledgement,
dynamic fallback or platform process is introduced.

Without apply, the creation behavior and report stay unchanged. The combined
report contains creation and application results. A failure after creation
reports the existing base and preserves the own executor's source/recovery
state, rather than deleting the base or announcing successful application.
Explicit sqlcmd plus combined apply is refused during parsing.

The new File subprocess test passes on both profiles with empty PATH and all
platform-discovery variables removed. It covers import/apply, active CF save,
a second create/load/apply, equality of every exported file including
ConfigDumpInfo, and a read-only repeat. All 29 parser, 26 File and 16 drop-in
CLI tests pass. These File results do not complete the full #817 goal.

The first independent review found a target-identity defect: the creation
report's File database name is a directory, not an explicitly named data
file. Reusing it could apply a sibling instead of `custom.1CD`. The permanent
regression reproduced the refusal without that sibling; the independent
review also confirmed the sibling-write counterexample. Application now
keeps the exact validated request path. Both sibling-present and absent
cases pass, checking the custom active/staged state and unchanged complete
sibling/backup bytes. The same reviewer approved the correction after
repeating all 71 tests and both custom-file scenarios. Independent checks
also verified failure reporting, retention of a refused stage and successful
later explicit application of that stage. This independent review covered
the File route; the subsequent SQL measurement is recorded below.

## SQL combined-command measurement

The clean `022d6b4a4283d3c3ca191fb9f54f4ee74b8c6184` iter candidate reports
that exact embedded commit and dirty=false, ignoring runtime identity
overrides. Its SHA-256 is
`d18ed7d52a3559f56695b41c8cab02389f214c4c1bcbf839ff6b3e89b4268523`.
The default build excludes platform-oracle. All candidate commands used an
empty PATH and removed platform-discovery variables; no native invocation
was used in this measurement.

Eight live cases passed: PostgreSQL and MSSQLServer, each with profiles
8.3.27.2214 and 8.5.1.1150, each using both create/import/apply and
create/load/apply. The clean-room source contains two catalogs, a document,
a common module and a language. PostgreSQL databases were created by the
candidate. Empty disposable MSSQL databases were provisioned by the lab
SQL helper to retain data files on the lab volume, then initialized,
loaded and applied by the candidate. This MSSQL run therefore does not
measure the candidate's absent-database CREATE DATABASE branch.

Every active export contains eight files including ConfigDumpInfo.xml.
All file hashes match the saved CF export and the export after loading that
CF into another disposable database. Each repeat reports nothing_to_apply.
Before/after repeat pg_dump DDL and sorted INSERT multisets match exactly;
for MSSQL the snapshots compare every table's column names/types and all
rows. Physical MSSQL index definitions were not included in this repeat
snapshot and are not claimed as measured here. All eight disposable
databases were dropped after the evidence was retained.
The immutable lab manifest SHA-256 is
`c736186506243f0506a10c765bd4f3e822426fb98964cc918c807d01326f5401`.

`cargo xtask check --base af4061f28d0c437f9d9cb4f09bc208554b5ece97`
on that source passed all 13 steps, along with
the physical-adapter policy and pinned strict OpenSpec validation. The
fresh full CI after integration of current master and the remaining
components is still required. Filled-table structural migration, other
metadata families and the complete #817 acceptance remain open.
