# SQL Server first-publication recovery Р Р†Р вЂљРІР‚Сњ physical proof (#817)

The first-publication adapter now seals destructive recovery from the physical
postimage observed inside the still-open publication transaction. An unverified
plan or rehearsal produces a pending record without an executable restore.
This corrects the independent seed review's P1; the complete #817 backend and
family matrix remains open.

## Contract

One dedicated TDS connection runs the checked work, verifies exactly one
committable transaction, invokes the fallible catalog/artifact callback, checks
the same transaction state/session/database, then commits and validates its
complete receipt. The callback writes exclusive files with sync_all before
COMMIT. Callback failure rolls back; an unobservable transaction or uncertain
COMMIT is reported as unknown. There is no postcommit pooled substitute for
proof. Prior v1 files are not rewritten. Dry-run and rehearsal script rendering
retain their COMMIT/ROLLBACK semantics.

The common catalog projection binds database identity, generated table
object_id/create_date, actual named table/column/index catalog fields, physical
partition/hobt/allocation identities, constraints, user-created statistics,
permissions, extended properties and direct dependency facts. It also binds the
selected system-view column schema. Approximate row/page counters and identity
progress are not structural definitions. Generated targets with unrepresented
storage features, callbacks or dependencies refuse. Restoration takes the full
generated table lockset and checks the captured proof and exact initial records
before any DELETE or DROP.

Complete metadata visibility is required: database VIEW DEFINITION, ALTER ANY
ROLE, and VIEW SECURITY DEFINITION when advertised by the server; server VIEW
ANY DEFINITION and VIEW ANY SECURITY DEFINITION when available establish global
callback visibility. Equivalent covering permissions work through
HAS_PERMS_BY_NAME. No grants, role changes or callback disabling are performed.
Missing visibility and existing core DML/database DDL/server DDL callbacks
refuse before mutation. An exhaustive concurrent server-wide catalog writer
matrix and cross-database dependency lifecycle are not claimed by this bounded
component.

SQL Server 17.0.1155.3 was measured. On this server SELECT itself can observe
XACT_STATE=1 with @@TRANCOUNT=0 in autocommit mode. State is captured in DECLARE
before returning the result; the explicit transaction must still be (1,1), and
the completion receipt (0,0).

## Evidence

The first permanent test failed because restore.sql existed without a
transaction-held catalog proof. After the fix, four first-publication unit
contracts passed. The SQL transaction tests passed 4/4, including a real
unscoped state/COMMIT receipt; the default unsupported client never executed
work or its callback. The benign catalog live tests passed 2/2: rollback on
callback failure; stable capture after commit; table/column/index annotation
refusal preserving rows; no-op core callback refusal; and physical column drift.

The public apply API was exercised on genuine generated Enum configurations for
8.3.27.2214 and 8.5.1.1529. Candidate PATH was empty; no native process ran. A
previously sealed own binary only initialized storage and saved/loaded the
retained source; the changed apply/recovery consumer was the component test
executable. Both profiles passed dry run, rehearsal without executable recovery,
exact three initial records in two enums, verified COMMIT, unchanged repeat,
benign index annotation refusal, and successful exact recovery. Independent full
SQL snapshots before and after restoration matched, including an unrelated
control row. Each owned database was dropped with physical path verification.
The 27 XML setup refusal was preserved; the successful setup saved the genuine
staged File copy to CF and loaded that CF without overlaying stored rows.

The public API receipt SHA-256 is
`283afe11a41099cd49405f338a9a00eed1fcb29a7f6f7588d7c515f1cc0220b0`;
test executable SHA-256
`591b0757b6248503f6e0224f2ba5147dd2d34f615435688a71d75852f4820727`.
These actual runs preceded only a mechanical extraction of three identical XML
name transports. A permanent before/after test proves identical emitted SQL
SHA-256 for callback admission, generated admission, generated catalog and
storage catalog, preserving vector order and sorted catalog order. The final
source does not claim a new public CLI run; integrated root CLI and independent
review are separate gates.

Final checks: `cargo test --locked -j1 -p ibcmd-config-apply --lib` passed
271 tests (12 explicit live opt-ins excluded from this offline invocation);
`cargo test --locked -j1 -p ibcmd-sql --lib` passed 44. The two new catalog
opt-ins and both-profile public API opt-in were separately executed as described
above. `cargo clippy --locked -j1 -p ibcmd-sql -p ibcmd-config-apply --all-targets
-- -D warnings`, formatting, staged physical policy guard/self-tests and strict
OpenSpec validation passed. The baseline retains every previous record and its
serialized prefix, appending only the four independently scoped records.
Full root CI/CLI integration and authentic older v1 artifact replay were not
performed in this component and remain integration/review work.

Primary SQL Server contracts:
[metadata visibility](https://learn.microsoft.com/en-us/sql/relational-databases/security/metadata-visibility-configuration?view=sql-server-ver17),
[partitions](https://learn.microsoft.com/en-us/sql/relational-databases/system-catalog-views/sys-partitions-transact-sql?view=sql-server-ver17),
[XACT_STATE](https://learn.microsoft.com/en-us/sql/t-sql/functions/xact-state-transact-sql?view=sql-server-ver17),
[COMMIT](https://learn.microsoft.com/en-us/sql/t-sql/language-elements/commit-transaction-transact-sql?view=sql-server-ver17).


## Follow-up: locked first-publication row state

The fresh independent review found that physical catalog identity did not bind
YearOffset or later extension rows. A permanent generated-SQL test first failed
because destructive recovery lacked the exact YearOffset guard. The existing
publication guard is now one reusable implementation used by publication and
restoration: it takes TABLOCKX/HOLDLOCK, compares the exact original YearOffset
row cardinality/value (including absence), and requires all six applied/staged
extension-state tables to remain empty before any persistent write.

Both-profile follow-up tests execute only the read/lock/assert prefix followed
by ROLLBACK for benign offset/ConfigCASSave drift; no destructive artifact
statement is reachable in those negative controls. A verification-only complete
row serialization compares every actual table before and after each refusal.
The ordinary first/repeat/complete restoration contract follows on the same
owned synthetic cases. Historical v1 scripts retain their original behavior;
the additional v2 row-state guarantee is not retroactively claimed for them.


The follow-up passed 272 config-apply library tests (12 explicit online opt-ins
excluded from that offline invocation), Clippy for all targets, formatting,
strict OpenSpec validation and the unchanged physical policy baseline. Both
actual profile cases passed all row-state negative controls and complete normal
recovery. Their receipt SHA-256 is
`2f1bbd9ba151266be696848e295ad5776a637e0500d208168b78fa36a4297b42`;
the sealed test executable SHA-256 is
`4bcfcecc53282e52097a6a6b06cf02f3f6526ccbd0509e766c668e8fd65bf85d`.
