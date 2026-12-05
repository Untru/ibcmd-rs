# Native-free configuration repair — #817

## Own PostgreSQL continuation rehearsal

The repaired first-publication states use the existing PostgreSQL planner and
transaction executor. The eight frozen mixed-EDS and enumeration continuation
replays exercised the library's rehearsal before publication and recovery,
but the drop-in CLI previously exposed only its publishing entry point.
Expose an explicit own `config apply --dynamic=disable --rehearse` option for
PostgreSQL main configuration only. This is not a native option, a repair mode,
a dry-run, or a publication: the real checked transaction executes, verifies
its postconditions and obtains the server's ROLLBACK acknowledgement and idle
state. No success message may imply an applied configuration. A failure to
prove rollback is reported as failure, with the existing transaction guard
retaining ownership of abort/disconnect. Unknown states keep the same
admission and recovery policy. File, MSSQL, extension, dynamic force/prompt,
and session termination options are refused before mutation. An ordinary
apply without this opt-in retains its existing execution and reporting. The
replay compares raw preimages within the same owned database after rehearsal
and recovery, and separately compares the measured native applied postimage.

## Distinct operation

`config repair` is not `config check`, `reset` or `apply`. The native File
controls keep a settled applied or prepared configuration byte-for-byte in
every repair mode, even with a missing metadata descriptor. A malformed
`deleted` service list or active generation history fails without writes.
The operation must not claim to fix arbitrary metadata by rolling back a
valid prepared configuration.

## Interrupted publication evidence

A real native first apply of a clean-room Coverage preparation was stopped
at observed progress messages on disposable File copies. The frozen original
stage is unchanged. At the beginning of structure processing, Config held
all 2614 prepared parts with `.new` appended, byte-, header- and timestamp-
equal to their ConfigSave origins. SchemaStorage status was 100, with original
DBSchema and empty generation markers. At data processing, status was 200;
the original schema remained published, `NewGenCreated` was a mini DBSchema
with 323 logical definitions, and 341 physical pending NG relations existed.
Some pending node relations already held generated records. None were old
application relations. Native repair of each image with default/commit/
rollback/fix-metadata produced the same result for its state: no-op at 100;
at 200 remove exactly the pending relations and reset only the schema
generation markers/status. In both states the prepared `.new` and ConfigSave
rows, Params and Files remained. Native check reads them without modifying
the database. A subsequent native apply completes on both repaired copies.

## Implementation boundary

Keep a raw, physically bound snapshot for repair. Use existing strict schema
parsers, typed physical-table expansion, native empty-generation constants
and backend publication machinery. A physical suffix by itself is not evidence
that a table can be deleted: compare the exact declared pending relation
census and definitions, the old published schema, and the observed generation
state. For File, stage all permitted table removal and SchemaStorage updates
in the existing atomic private generation and verify before publication.
SQL uses the same measured planner with transaction and catalog preimage
proofs. Subsequent apply may use a verified projection of redundant `.new`
copies and prepared service artifacts, but the backing physical source
identity remains the actual unmodified image until one atomic publication.

The first File recovery binds every pending logical definition and number
to the plan derived from the complete actual preparation, and every one of
the old physical definitions to the independently retained clean-room
creation catalog. No extra ordinary or NG relation is implicitly expendable.
Status 200 may be captured during secondary index construction; observed
indexes must be an exact ordered nonempty prefix of the planned indexes
when indexes are declared, and every field matches. An empty application
relation or the proved typed prefix of its generated initial records is
admissible, never unexplained application rows. A first native continuation
leaves prospective mobile/EDS records for the next apply; the operation
clock and exact staged external owner vector bind them, and the next
publication generates a fresh mobile UUID. The native two-profile matrix is
recorded in [native controls](evidence/native-config-repair-20261203.md).

Measure the later status/commit branches and both SQL backends independently.
Neither the no-op route nor the first status-200 rollback closes the complete
recovery acceptance by itself.
