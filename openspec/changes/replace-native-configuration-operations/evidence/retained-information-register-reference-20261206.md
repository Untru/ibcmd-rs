# Retained independent InformationRegister membership (#817)

The existing typed retained-register implementation at
`ea139c415f1ccde3cad57d35823c2876397bc4e1` already admits the
declared ordinary independent nonperiodic register contract. The new
File regression exercises the existing behavior; it does not widen
admission or claim a new native measurement.

## Populated File coverage

Public fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
`cargo test --locked -p ibcmd-config-apply --lib retained_information_register_own -- --nocapture`
passed both tests (2 passed, 0 failed) with each test running both exact
profiles (8.3.27.2214 append-only / 8.5.1.1529 exact allocation).
No native 1C executable was used. The prior string-only scenario is
retained; the second case uses a real populated Catalog row as the
retained direct-reference value.

- Add the first own attribute to populated dimension/resource rows. The
  reference has a 16-byte binary physical value, an all-zero initial
  default and the exact CatalogRef XDTO property.
- Preserve all row counts, keys/index definitions, dimension/resource
  values, nonzero surviving reference and unrelated Catalog row while
  adding, populating and retiring another attribute.
- Require exact deletion markers, unchanged descriptor and physical
  preimages. Refusals do not change the File image or previous backup.
- Restore the actual pre-deletion backup to a disposable File copy and
  reapply the original pending stage. The complete DBNames, register
  definition/indexes, values, registry bytes and XDTO match the directly
  applied postimage; repeating the settled reapply does not rebuild.
- 27 append-only allocates above the published maximum after retirement,
  keeps the old ledger entry and refuses reuse of an identical retired
  UUID. 1529 historical reuse remains an explicit unchanged refusal;
  this is not evidence of native register-specific retirement lifetime.

The resource and reference-member types are already within the initial
register and direct-reference evidence boundaries. No new type, role,
allocation mode, backend or descriptor family was admitted here.

## Preregistered SQL custody

The existing `tools/own-retained-physical-owners-sql.py --register-only`
runner has a complete populated register add/retire/recovery path. Its new
`--run-id` option deterministically declares the exact disposable root,
database names and physical directory paths before any creation; the
existing per-database catalog absence, connection and physical ownership
checks continue to control creation, snapshot, recovery and drop.
`python -B tools/test-own-retained-physical-owners-sql.py` passed all 35
tests, including deterministic distinct names and refusal of invalid UUID
or repeated identities. Run IDs are not reusable over an existing root.

The actual SQL acceptance matrix is recorded separately from the above
File test; this document does not claim it before a sealed run completes.

## Cleanup

The File and Python test cycles used unique F: temporary namespaces. All
four completed/cancelled scratch namespaces were verified absent (zero
remaining entries). Only the owned build cache is retained for the
imminent sealed candidate build; SQL case cleanup records are generated
by the custody runner. No source export or disposable test database is
committed. The overall #817 checklist remains open.
