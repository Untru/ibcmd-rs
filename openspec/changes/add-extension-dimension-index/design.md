# Design

The register's dimension order determines the clustered key. An ordinary
secondary key moves the indexed dimension to the front, preserving every
other dimension in declaration order. Resources and attributes do not enter
the key. Reuse the same typed physical projection as the primary key.

Allocate the ByDims number from the extension's existing name allocator
under the dimension identity after the new register's field allocations.
A field number cannot substitute for a ByDims number. Never infer a number
from adjacent rows in a retained ledger. Historical allocations can have
gaps. Leave pre-existing schema entries and service rows intact.

Only the exact measured profile can plan this additive transition. The
first dimension is already the leading key. Its explicit index, multiple
new dimension indexes, non-dimension indexes, additional ordering, edits to
existing keys and unsupported physical layouts require separate evidence.
Reject them before staging. Keep existing readback, owner and publication
checks. No platform command is executed.
