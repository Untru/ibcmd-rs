# Retained PostgreSQL EDS Table Field removal

The retained append landed in #995. The historic inverse in `9a6086c4`
published and restored this Field on PostgreSQL 8.3.27.2214 and
8.5.1.1529. The same inverse projection already drives the accepted File
operation. Reuse it under the PostgreSQL transaction with the full staged
inventory and exact prior row and schema checks from the append.

An inline Field does not have its own ConfigSave descriptor row. The
measured inverse changes the existing Table descriptor and its version,
with an empty deletion marker. Validate the removed identity against the
effective descriptor graph before replacing Registry, XDTO and the EDB
owner. Preserve the existing PostgreSQL clock and owner-vector rules.

Before this change the exact paired control restored the SHA-verified
historic stages into two disposable PostgreSQL databases. The apply guard
refused the removal on both profiles and left the complete held state
unchanged. For acceptance, compare all 29 XML payloads and the 14 restored
native File streams (12 EDB and two service-cache rows). Also verify the
historic PostgreSQL owner vector, unchanged relation identities and
failures, and a settled repeat. Keep archived input and database snapshots
outside Git.

The scoped candidate `fa0b19f0` matched both profiles. All 29 XML
payloads, the 14 independent native File streams and the complete
PostgreSQL owner vector were verified on each profile. An unrelated
deletion in ConfigSave and an unfinished active row were separately
refused with the entire preimage unchanged. The repeat was unchanged.
Both disposable databases, their tablespaces and all scratch were
removed and checked for absence.
