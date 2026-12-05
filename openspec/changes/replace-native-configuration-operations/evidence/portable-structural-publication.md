# Shared structural publication plan and typed conservative rows

## Scope

The common planner now privately retains the complete original S1 engine
`Plan` and exposes it through `PublicationPlan::structural_plan()`. This
includes every object/table operation, typed copy/default model, schema,
DBNames/version and derived-cache rewrite. Existing SQL compatibility fields
remain owned by the existing engine; no SQL statement is interpreted or
translated by the portable or PostgreSQL adapter.

`ChangeContext::verified` keeps its existing signature. The optional
crate-private structural-facts builder seals the complete source fingerprint
and physical publication identity. PostgreSQL reads actual predefined-table,
extension and registration state under the complete initial lock set. Missing
or stale facts refuse before a structural plan is admitted.

The original conservative gate algorithm now reads through a typed row view.
Its SQL adapter retains the existing queries, options and body/descriptor
comparators; its snapshot adapter reads actual stored source parts. The S1
decision still performs reason classification, independent-decoder agreement
and the unexplained-change blocker check. `admit_unverified_roles` remains
false, and production registry/XDTO skip options remain false.

The resulting common output consumes the stage while retaining its original
headers, writes DBNames and its version, applies each cache's `set_creation`
policy, advances the existing mobile-version ring, and publishes both
DBSchema and the main idle SchemaStorage image. Transport splitting preserves
full attribute bits, original row spelling and creation policy. Cache
selection recognizes `.si` case-insensitively; the existing engine's separate
exact `siVersions` lookup is not broadened here.

Every current File, PostgreSQL and MSSQL-first consumer explicitly refuses an
unconsumed structural plan before mutation. This component enables planning,
not PostgreSQL or File structural execution. Existing first/body plans with
no structural operations retain their execution paths.

## Failing-first and retained native evidence

The previous candidate refused a genuine added-string stage at the shared
check's `ColumnAddedOrDropped` result. After extraction, the complete S1 plan
is admitted and the public PostgreSQL executor instead refuses at the explicit
unconsumed-plan guard. The configuration/service/schema fingerprint stays
unchanged and no recovery/publication artifact is written by that refusal.

The positive planning inputs are disposable copies of the previously retained
native PostgreSQL synthetic `seed-plain` references from the typed DDL study:
8.3.27.2214 and 8.5.1.1150. Both contain real `SortKey` catalog attributes,
DBSchema/DBNames and complete native service caches. No new native process
was run and the retained reference databases were not modified.

A new string attribute is generated in a source copy. Own CF save and a strict
`cf load` patch of only the canonical changed catalog preserve the original
root record format and all unrelated opaque records; config load stages the
result in the disposable clone. The already reviewed unchanged-body proof is
a dependency, not reimplemented here.

Both profiles passed, with PATH empty:

| Check | 8.3.27 | 8.5.1 |
| --- | --- | --- |
| Full original engine Plan retained | passed | passed |
| Registry and XDTO cache rewrites included | passed | passed |
| DBNames/version/cache header and schema postconditions | passed | passed |
| Exact staged payload/header retention | passed | passed |
| Missing facts, stale source/header/schema/physical binding | refused | refused |
| Public unconsumed-plan refusal, original source preserved | passed | passed |

The explicit opt-in plan unit test reads through real locked backend facts;
it performs no publication. Separate public API tests prove the refusal.
Ordinary unit tests cover conservative descriptor/layout/unknown blockers,
source/fact seals, native cache creation rules, multipart growth and all
32 attribute bits, including uppercase cache suffix/original-name retention.
The existing 26 conservative/query-contract tests remain unchanged and pass.

## Setup observations kept separate

The global metadata editor rewrites empty-element spelling and indentation.
Strict XML import therefore refused its edited catalog; the saved diff shows
formatting differences, not demonstrated metadata loss. The strict comparison
was preserved, and canonical compiler output was used for the CF patch.

A direct first-attribute addition against the earlier no-attribute baseline
also exposes the existing shared registry class-lifecycle refusal. Neither
registry/XDTO generation nor admission was skipped. That lifecycle work remains
separate; using a complete retained native attribute baseline does not claim
that own first publication of arbitrary attributes is implemented.

## Verification and remaining work

- Config-apply ordinary tests, all targets: 268 passed, six explicit opt-ins
  ignored; four selected real plan/refusal runs passed separately.
- Protocol vocabulary/schema crate: 29 passed.
- Original conservative/query-contract tests: 26 passed.
- Config-apply clippy, all targets with `-D warnings`: passed.
- Four real PATH-empty plan/refusal checks: passed.
- `cargo xtask check --base 428fbc38`: five steps passed, including workspace
  crate clippy and root compile check. This explicitly scopes the child
  component against its reviewed dependency base.
- OpenSpec strict and physical-adapter checks are retained with the manifest.
  Only two reviewed empty module registrations are added; every previous
  baseline occurrence is unchanged.

PostgreSQL empty-table DDL, exact physical restoration, File/MSSQL common-plan
consumption, populated migrations/default/RV policies, structural operation
coverage and the complete #817 acceptance remain open. The private immutable
manifest binds source files, test executables, commands and detailed receipts.

Immutable private manifest SHA-256:
`0963d7b5bb7342a7183e63b342701728cd7a42e8ef4f2e58d58a3f90c500ab33`.
