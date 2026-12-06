# Integrated first-publication and configuration-read increment

Scope: #870, #871, #872, #873 and #874 under #817. The accepted snapshot and
portable planning foundation is master `972ceb2603dc16f3e76f11cafaea73983e8b95a9`.
That foundation passed all 46 local `cargo xtask ci` steps and required hosted
checks after two equivalent corrections to pre-existing strict Clippy findings.

The integration preserves the reviewed component histories: File `df1cb7f4`,
PostgreSQL `c2a91d1c`, SQL Server `af990312`, CF save `1558934e`, and
PostgreSQL query provider `997184bc`. The physical-adapter baseline is the
semantic union of the accepted base and nine reviewed empty new-file
registrations; no prior occurrence allowance changed. The combined CLI has one
create/apply flag, distinct File and PostgreSQL create routes, and shared
explicit target-platform selection. No source dialect default selects the
physical target for a nonempty staged publication.

Targeted evidence before the final integrated gate:

- Actual File CLI: both 8.3.27.2214 and 8.5.1.1529, create/import/apply/export,
  create/import or load/apply, independent backup and empty-stage repeat;
  exact native registry index checks and refusal before replacing the base.
  The corrective branch passed 16 descriptor-bound snapshot and 26 public
  File tests. An additional actual path-bound settings regression passed on
  the integrated branch. All integrated File and drop-in CLI suites passed.
- PostgreSQL: 21 owned snapshot protocol tests after the new unnamed-target
  regression; 218 previously executed crate units, both-profile first-plan
  fixtures and actual CLI refusal/route tests. Native export query suite
  35/35, PostgreSQL client 19/19, protected reader 24/24. The independent
  read-provider review is satisfied by Idle ordinary-table census, `LOCK
  TABLE ONLY`, held OID recheck, complete declared physical sizes, exact
  receipts, and rollback on refusal. An out-of-scope concurrent hostile
  relation replacement is rejected before data read/publication; no claim is
  made to prevent every transient server lock in such an unsupported race.
- CF save: 317 core/CF/V8 tests, four row-save controls, exact packed native
  fixture rows over the synthetic PostgreSQL endpoint on both platforms,
  main and `--db`; `--db` never selects ConfigSave. The same four positive
  actual CLI cases pass again after the stronger #874 reader integration.
  Existing File save and research CF paths retain their behavior.
- SQL Server: 223 config-apply, 159 MSSQL-live and 20 platform-spec units
  passed, one existing opt-in test ignored. Exact measured schema-service and
  empty extension registry column/index admission was added after independent
  review. Own local SQL Server rejected the default TLS trust chain before
  configuration data writes; the disposable database and storage files were
  removed. No server policy, certificate or account was changed.

This increment is not the whole #817 acceptance. No live PostgreSQL or new
SQL Server first-publication matrix is claimed for the integrated candidate:
the authorized isolated PostgreSQL cluster attempt was rejected before
execution, and no ordinary configured login was available. Local MSSQL
requires a normally trusted certificate or an explicitly approved local-only
operator opt-in. Existing-configuration migrations, extensions, repair,
dynamic variants and remaining command families are separate work. The full
both-profile/all-backend matrix and release gate remain open. No platform
executable was invoked by the candidate tests.

The component worktrees and build targets were removed after their focused
cycles: File original and correction, PostgreSQL executor, SQL Server executor,
CF save and PostgreSQL queries. The temporary disposable MSSQL database,
MDF/LDF and lab directory are verified absent. One older blocked empty
PostgreSQL executor temporary directory has zero bytes and no active process;
it is recorded in the handoff, not retried through a different deletion route.
The integration build cache is retained only for the next planned narrow
verification, then cleaned before reusing the accepted-foundation checkout for
the full CI gate.
