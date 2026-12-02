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
ConfigDumpInfo, and a read-only repeat. All 29 parser, 25 File and 16 drop-in
CLI tests pass. Independent review, SQL backend runs and the fresh combined
CI are still pending; these File results do not complete the full #817 goal.
