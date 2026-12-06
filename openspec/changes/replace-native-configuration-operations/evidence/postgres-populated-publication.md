# Populated PostgreSQL publication: incremental evidence

## Measured policy and implementation

The two platform-profile native oracles rebuilt an affected string table
through a new generation. They omitted the integer physical version column
from INSERT SELECT, producing version zero and a new xmin. Existing values
and multiplicity survived; an added variable-string attribute received the
empty string. This evidence does not establish a universal runtime
DataVersion formula or the policy for other newly added logical types.

The candidate uses the shared full S1 plan and its typed copy mappings.
It does not translate SQL Server expressions. It retains original heap,
index and type identities and their data/xmin/ctid in an explicitly reported,
owned recovery namespace. A declared index's unavoidable public row/array
type lease is reserved and sealed with its exact original linkage.
The neutral index-type reader and complete raw catalog reader remain the
single owners of those facts.

Recovery requires both exact original retained state and exact sealed public
postimages. Finalization accepts committed public DML only when the public
identities and persistent definitions, all type leases, and retained state
are intact. It binds the actual current public rows and plain-table MVCC
state before destruction and checks they remain unchanged before commit.
Only the owned retained generation is dropped; no records are reconstructed
from pack data to claim original MVCC identity.

Populated publication additionally requires existing database CREATE,
public-schema CREATE/USAGE, catalog-lock and closed schema-default-ACL
capabilities. It never grants permissions or changes roles. Existing
first/body/no-op and empty routes keep their separate admission paths.

## Completed checkpoints

- Both profiles passed a real added-string and a real string-widening
  lifecycle: two records in the affected application table, apply, checked
  repeat, exact original recovery, reapply and explicit finalization.
  These four receipts predate the finalization-DML follow-up.
- Executable SHA256
  `e03637e39989c7b7ba92a59f175912aa507337c3ace9e722fff80235ff85e5d6`
  passed two public-DML finalization cases and fourteen refusal/rollback
  cases across both profiles. The latter include rehearsal, a real late
  server constraint error, same-value updates of public or retained rows,
  retained index-type annotation, artifact-output tampering, public
  definition drift and public table replacement. Every disposable clone
  was dropped in finally, followed by CHECKPOINT. Candidate PATH was empty;
  the candidate invoked no native process.
- The public-DML finalization tests first failed on both profiles because
  the original strict path rejected ordinary committed public writes.
- A serial package library check passed 236 tests with 10 opt-in tests
  ignored. Physical policy validation and pinned strict OpenSpec passed.
- A package-wide parallel test attempt failed with Windows os1455 while
  mapping Rust metadata (pagefile/commit pressure). It is an environment
  failure and supplies no product acceptance evidence.

## Final-source destructive-admission follow-up

The publication precommit check binds every sealed public relation identity.
A real DROP RESTRICT failure test passed on both profiles, preserving both
source generations and their later exact recovery. Its initial assertion
incorrectly required server detail text omitted by the client; the corrected
assertion verifies SQLSTATE2BP01 and the exact retained namespace. Production
rlibs were unchanged by that test-only correction.

The pre-hook checkpoint completed twenty-six candidate scenario/profile
pairs: four string lifecycles, two scalar-default lifecycles, two successor
lifecycles, two DML finalizations, two server-dependency failures and fourteen
rollback/drift cases. Both reference inputs remain expected admission reds.

A subsequent isolated safety probe established that a global DDL callback
installed after publication could change a separate unrelated schema during
resident recovery/finalization. Original observations are retained privately.
The bounded fix repeats the existing no-global-hook admission under the
complete initial transaction locks before any resident mutation. It changes
no first/empty route and introduces no role, grant, dependency or lock mode.

Final executable SHA256
`4b2ff95a2b3009dc259750e3c5f3de75972c19902d76f8add3cb432287d64114`
passed four benign/no-op hook-presence refusal cases (both operations and
profiles), preserving all bound data and unrelated control rows, followed by
two ordinary no-hook widening/repeat/recovery/reapply/finalization lifecycles.
The original effect payload was not repeated for verification. Earlier
checkpoint receipts remain historical and are not relabeled as this binary.

The strictly verified Date/Boolean/Numeric/Reference CF inputs subsequently
ran on isolated native-oracle clones on both profiles. Native used date
`0001-01-01 00:00:00`, FALSE, numeric zero cast to precision12/scale3 and
sixteen zero reference bytes. The complete native measurement manifest is
SHA256 `53a90f53238415aa89ef52888f4194621f95f81ceeb4527cee8f3c3a96020f83`.
Both clones were dropped and the two private caches/results stayed below
the approved three-GiB budget.

Three-scalar candidate lifecycles passed on both profiles, including exact
recovery. The original four-type input instead exposed an explicit shared
`catalog::type_entries` reference-pattern refusal before PostgreSQL copy.
The reference case remains open; no backend mapping guess replaces it.

Two real consecutive widenings first demonstrated the old lifecycle gap on
both profiles: B committed but A could neither recover nor finalize its
now-replaced public identity. The new typed active-lease conflict guard
refuses B before mutation. Both-profile tests then finalized A while
preserving the staged B source, applied/recovered/reapplied B and finalized
it successfully. Full typed successor-chain support remains open.

Related-table/section mappings, broader structural operations, final CLI
verification and fresh independent component review remain open. The
complete parent task and issue #817 are not completed by this cohort.
