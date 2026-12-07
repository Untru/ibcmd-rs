# Ordinary CF database load — #877

Apply the shared checked Source accounting only to `infobase config load`
on the three database backends, rather than the research script-only
or unrelated CF/XML overlay interfaces. The existing CF and V8 Source
reader can account for the actual input and verify one full raw DEFLATE
stream without materializing decoded non-service rows. Retain the existing
physical container ownership and duplicate entry checks; use fallible
collection allocation and a cooperative check through intake and payload
verification. No arbitrary compression ratio, size cap or permissive decoding.

The ordinary measured archive version format and strict database version map
are distinct. Reuse the existing configuration-service domain parser with
strict framing. The measured ordinary archive counts either all pairs (with
or without embedded identities), or exactly two fewer pairs than serialized
with the three service identities omitted. Bind every ordinary name to the
physical archive's inventory, with no case-colliding physical identities.
Expand `root`, `version` and `versions`; preserve their known counted values
where applicable. The fresh versions-row identity is separate from the
archive generation. In a two-pair-deficit envelope it is serialized order,
not map order, that determines the unconsumed identities. Preserve all packed
non-versions data. Drop the archived `deleted` marker and generate the target
removal list via the existing backend-specific staging path.

Existing File private-generation replacement and PostgreSQL transaction
staging only consume a successfully prepared row set. MSSQL similarly
completes archive intake before writing its bulk stage. Keep the strict own
generated database versions parser unchanged. Do not synthesize service caches or
admit new first-publication or extension states in this load increment.

An ordinary archive may carry the canonical archived `deleted` removal
list (discarded and recomputed for this destination), but a matching
versions entry does not authorize unfinished or dynamic platform operation
rows. Reject case aliases of the removal marker as well as any unfinished
marker/suffix or dynamic alias before conversion.

The load's final publication gate is part of the operation's cancellation
boundary. Use the File writer's guarded verified-candidate callback, not
only a check before copying/writing. For PostgreSQL use the existing
transaction ownership marker, complete locked snapshot, measured ConfigSave
admission, exact command and COPY receipts, actual postimage and precommit
cancellation. For SQL Server use dedicated local temporary stage rows and
the existing transaction/receipt owner; parameterized transfer to the
private session does not create a persistent tempdb table or scratch files.
Rebind the complete preimage (including the Config names used for `deleted`),
check only measured ordinary target layout, verify all actual prepared and
retained records, then check cancellation before the explicit COMMIT. An
unsupported client cannot execute any of that work. Script-only extraction
retains its separate bounded renderer/artefact contract.

Before name-based SQL locks or metadata reads, admit the six ordinary local
core table identities, including complete unfiltered row visibility. Compare
these identities under locks and before publication. MSSQL's source read
uses a dedicated held transaction and the subsequent writing transaction
rebinds the same IDs and complete physical preimage; PostgreSQL compares
catalog OIDs against the held snapshot. Refuse a nonordinary or replaced
relation rather than querying/publishing against an unrecognized storage
layout. The ordinary active roster uses the existing measured native
database counted-prefix parser (distinct from the generated strict archive
conversion) and complete physical/service owner proof shared with reset.
Unfinished, unlisted or dynamic active content cannot become `deleted`.
Preserve settled schema and reject unresolved dynamic Params or unfinished
schema generation; File checks the same physical context on the same locked
descriptor. No service state is synthesized to make admission pass.

The existing native measurements are historical evidence; re-run only
small retained and synthetic fixtures with the candidate and no platform
tool, including both measured profile exports, exact non-service packed
payloads, strict negative cases and previous File backup preservation.
No new actual SQL writes or native platform invocations are part of this
extraction. The full live acceptance matrix stays open.
