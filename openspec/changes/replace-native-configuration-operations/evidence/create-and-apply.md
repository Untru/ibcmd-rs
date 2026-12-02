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
CLI tests pass. SQL backend runs and the fresh combined CI are still pending;
these File results do not complete the full #817 goal.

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
later explicit application of that stage. No live SQL run was claimed.
