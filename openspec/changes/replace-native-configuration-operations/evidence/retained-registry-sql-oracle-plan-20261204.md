# Same-stage SQL oracle for retained registry-only descriptors (2026-12-04)

`tools/native-retained-registry-sql.py` prepares the actual matched
native/own lifecycle for the nineteen isolated retained registry edits
on each SQL backend (38 profile/backend cases). It is opt-in and remains
read-only in its default mode. The two exact native installations and
the frozen generated four-MB source controls are checked; the proposed
candidate is bound to its SHA-256 and full clean embedded commit before
execution. The current SQL adapter checkpoint `af835bac221a379a75327efb35fe8ac8d58b4b00`
was built clean in the iter profile, binary SHA-256
`a8fa825f6a0ac8e73a899ee8840ff998f314b83cbf08b5738c1ae11820dd8f5d`.

For every case the script initializes an owned small SQL base, prepares
one **actual native** stage, and copies that exact stage to a second owned
database (MSSQL backup/restore with explicit F data/log paths; PostgreSQL
template copy within the verified F cluster). Before either apply, it
requires identical complete row and catalog censuses. It captures native
and own before/staged/applied/repeated states and the canonical source
exports. On a successful candidate apply it separately reverses the
controlled source edit through the own XML import, apply and export.
A refusal is reported with the exact stage-preservation comparison.
Only generated owned names/paths can be cleaned; any uncertain custody
or live client causes retention. A native reference can complete even
when the current 1529 candidate correctly refuses its undeclared SQL
capability.

The physical comparison reports every changed table, named service
payload part and schema/catalog difference, keeping exact decimal
representations. Stable roundtrip evidence is distinguished from raw
strict equality; regenerated clocks and service UUIDs are not silently
normalised or accepted. The script retains the complete synthetic local
receipts so newly discovered native effects can be classified before
enabling the exact SQL capability.

## Verified dry-run and comparison logic

- `python tools/test-native-retained-registry-sql.py`: five offline tests
  passed. They cover complete row order independence, payload vs header
  differences, application/catalog drift, duplicated/missing service
  census, exact backend binary representation and decimal precision.
- The comparison consumed saved actual synthetic SQL Server before,
  stage and applied Catalog controls (73 tables and 31 service parts):
  the stage-only import and preserved application data/catalog were
  correctly distinguished. These are independent prior controls, not
  evidence of the new registry SQL executor.
- A read-only invocation of the exact PostgreSQL census against the
  verified F lab cluster's existing tiny disposable fixture read 72
  tables and 30 service parts and proved exact self-comparison. The
  census did not mutate or create a database.
- The selected EventSubscription two-profile/two-backend plan (4 cases)
  and full retained plan (38 cases) passed their input/helper validation.
  At the check the free space was 16,158,900,224 bytes, mandatory SQL
  reserve 21,474,836,480 bytes. The selected estimated peak was
  2,785,017,856 bytes; the complete estimate was 3,640,655,872 bytes.
  Both were ineligible. Execute one backend or selected cases first
  when disk capacity is restored, without reducing the reserve.

No SQL database was created, restored, dropped or written during this
verification. Live same-stage native and candidate runs for all of these
families, and the subsequent typed interpretation of their observed
service differences, remain acceptance work. The File native Role and
membership matrix remains independently required.
