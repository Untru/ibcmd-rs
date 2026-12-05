# Complete extension-bundle staging proposal (#817)

The existing named SQL staging compiler is not an atomic batch writer. It
compiles selected children, then calls `execute_configcassave_stage` for
each changed namespace, each call owning an independent transaction. It
also stores offline compiler base rows in a process-wide one-shot cell;
compilation of a second genuinely changed child can fail. Neither behavior
is suitable for the public complete-bundle contract.

The new pure `ibcmd-mssql-extensions::extension_bundle_stage` module is the
shared planning boundary for File, PostgreSQL and MSSQL. This is **not a
connected import command** and does not authorize database writes.

## Plan contract

Before compilation, a backend adapter must acquire exactly one protected
generation. It must prove ordinary table layout, visibility, settled
extension/main state, exact physical multipart framing, current registry
and stage table census. The adapter supplies independently computed target
and base preimage fingerprints for the rest of the physical state, alongside
the exact relevant graph rows and registry fields. It must re-read the same
physical facts under the publication lock; merely allocating any digest is
not proof of a generation. A caller also owns complete source directory
and file identities and their recheck before publication.

`BundlePreflight::new` admits the exact complete existing local registry
and one child name for every member. It uses the same portable name rule as
export, rejects duplicate/case-aliased or unexpected names, binds measured
registry fields including raw clock/epoch/envelope and local master, and
validates each complete reachable CAS graph, nonnil manifest identity,
SHA-1 and packed stream. Equal CAS addresses across peers or stages must
also bind equal packed bytes, not merely equal digests. Logical and
physical storage name comparisons reject case and trailing-space aliases
without renaming the stored names. Both
exact 2214/1529 profile formats are typed; no platform is selected from an
unrelated root. The first narrow scope requires an empty `ConfigCASSave`.
Prepared stage replacement, distributed scope, named security-profile staging,
creation and deletion remain separate acceptance work, not silently discarded
rows. The older empty-security-profile stage admission is retained.

After the independent compiler/source/semantic and nonstructural or physical
transition checks, `finish` requires a complete candidate graph for every
registered name, including unchanged peers. The root logical identity
belongs to the existing target; the captured `configinfo` identity and its
opaque descriptor are preserved, not imported from an unrelated CFE,
generated from speculation, or changed to resemble a signature. The
existing stage manifest writer supplies the new content mappings. Every
candidate graph is fully verified. Unchanged exact content does not produce
a staged namespace. A late invalid peer returns no proposal at all.

The result retains all exact captured registry rows/selected CAS graphs,
the target and base fingerprints, and one borrowable complete set of
namespaced physical stage rows. A backend must call `verify_preimage` on a
fresh, complete protected capture. No API commits a single member. An all-
unchanged or empty registry yields no mutation and no replacement generation.

The direct SQL adapter captures ordinary Config and ConfigCAS physical parts
including name, clocks, lengths, attributes, part ordinals and packed bytes,
the full registry and settled schema/offset on one held snapshot. The base
provider is also derived within that snapshot, not through a later pooled
query. Publication locks the same relations against mutation, takes an exact
new capture, verifies the complete prior plan and the caller's source
recheck, and writes only ConfigCASSave. The same transaction must prove the
complete inserted stage and unchanged active/base/registry preimages before
confirming commit. A changed or invalid later peer cannot commit a prefix.

Use the existing ordinary SQL storage family's clock convention: one server
clock at second precision for the entire proposed stage, PostgreSQL local
timestamp under the measured absent date-offset table, SQL Server UTC with
the admitted database YearOffset (0 or 2000). Both creation and modification
are explicitly bound to that clock; compare the actual typed clock and all
other row fields/payloads on readback. This is an own ordinary staging
contract, not a claim of native timestamp-byte parity. No registry time or
epoch, active CAS, application, tenant, authentication, licensing or opaque
descriptor is rewritten by the SQL adapter.

## Remaining implementation and verification (not proved here)

- Decouple the offline source compiler's base-row scope for sequential
  multiple children, or use a sealed own offline compiler process for each
  child that cannot write the database. Reuse the admitted common base
  descriptor context; prove each source and output against the corresponding
  active graph. No native compiler/DB subprocess fallback.
- File: one `WriteSession::mutate_at_snapshot_guarded` of the complete
  `CONFIGCASSAVE` mutation, with retained active/registry/base state and
  verified backup/recovery; PostgreSQL: one protected transaction, validate
  all preimages, write the whole stage and verify exact rows before commit;
  MSSQL: one built-in `SqlSession` transaction and exact stage readback, not
  a concatenation of named BEGIN/COMMIT scripts. Timestamp/physical row
  semantics must be independently admitted. Never allocate registry epochs,
  set auth/licensing/tenant flags, or treat staging as active publication.
- Verify same-generation drift, cancellation, late invalid input and
  publication failures, exact rollback/recovery, unchanged repeat, and both
  profiles for each physical backend on compact disposable fixtures. Exact
  input tree ownership, native archive/bundle and `--no-check` behavior,
  prepared stages and unsupported lifecycle states remain open.

Test-first checkpoint is `255633b5965e9eb3fa8113682e0c22c3b29752d4` (the new
integration suite imports the still-absent planner in that revision). The
suite covers both profiles and three typed backends, two changed children,
exact unchanged and empty proposals, complete preimage drift, name/registry
identity and profile gates, invalid later CAS/rows and retained manifest
identity. Run `cargo test --locked -p ibcmd-mssql-extensions --test
extension_bundle_stage` on the coordinated integration target. This source-
only change was formatted and diff-checked; no Cargo, native operation,
SQL, fixture/database files, or new disposable scratch was used. Live
atomic staging and the public command remain open until implementation and
the required proof.
