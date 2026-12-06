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
completes archive intake before writing its bulk stage. Keep the strict normal
database versions parser unchanged. Do not synthesize service caches or
admit new first-publication or extension states in this load increment.

The existing native measurements are historical evidence; re-run only
small retained and synthetic fixtures with the candidate and no platform
tool, including both measured profile exports, exact non-service packed
payloads, strict negative cases and previous File backup preservation.
No new actual SQL writes or native platform invocations are part of this
extraction. The full live acceptance matrix stays open.
