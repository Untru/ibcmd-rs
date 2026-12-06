# Initial common attributes (#907)

## Decision

Recover the reviewed ordinary CommonAttribute planner from `3da6a974c`,
`60d04f721`, and `70fc531b6`. The existing closed descriptor round trip proves
the entire owner before the service and physical phases. Apply only the
ordinary content/use map through the typed first-use allocator; allocate each
shared field once, preserve the measured order between the owner's attributes
and sections, and resolve reference patterns using the actual allocated table
identities. Indexed shared document fields retain their own `ByField` identity
without adding an unrelated key to the standard date index. XDTO includes the
same typed fields and validates XML names; source and physical plans share one
graph. Existing incremental admission stays unchanged.
Unindexed information-register shared fields participate in the measured
record and key XDTO layout. Accumulation-register shared fields receive
their own physical property index identity for the measured plain-index,
non-splitting layout; these identities do not replace document indexes.

## Boundaries

The historical independent and simultaneous data-separation controls require
system-schema lifecycle and separator-state changes, not ordinary common-field
allocation. They remain explicit refusals before publication. No tenant,
authentication, authorization, licensing or host state is created or changed.
An owner whose shared-field applicability is not represented by the measured
physical family is refused rather than silently losing its field. No new
dependencies or arbitrary field-size cap are introduced.
Separation settings and references remain outside this ordinary contract;
additional-order shared indexes on accumulation registers, indexed shared
information-register attributes, and the plain-shared-index/totals-splitting
combination have no independent accepted layout evidence here and refuse.

## Verification

Replay the public descriptor controls on both exact profiles with the current
planner. Test physical fields, indices, XDTO and names, ordinary use maps,
reference/composite types and invalid indexed LOB or invalid XDTO names.
Verify the same portable plan across File, PostgreSQL and MSSQL timestamps and
an own File XML/CF roundtrip; actual SQL lifecycle remains separate evidence.
