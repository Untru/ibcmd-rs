# Settle-local named extension CFE save (#891)

Read the existing settled local registry and the exact reachable active CAS
graph through one held File or SQL metadata snapshot. Preserve the packed
configinfo, every logical name and each referenced packed body. Validate
physical multipart census and hash before publication. Derive the 2.20/2.21
source dialect from the measured 80327/80501 archive format; an explicit
incompatible dialect is an error. Exporting a CFE does not need to reconstruct
an XML tree or base-reference index. No database data is written.

Reuse the Source-policy checked Format15 CFE container writer, exclusive
temporary publication and output identity custody. Refuse an existing output
or changed parent/temporary binding; never delete an unowned replacement.
The no-clobber publication point is irreversible, so subsequent temporary
cleanup failure must not be reported as a successful rollback.

Only the active, settled, ordinary local case is admitted. In this case
default and explicit `--db` are identical. Pending main or extension stages,
next-generation registry or restructuring, dynamic or unfinished schema
state, conflicting registry/dialect, and unclassified relation/manifest
format refuse before publication. No registry property/security change,
registration, extension stage/apply, native tool or base XML conversion is
part of this increment. Full prepared save and live SQL acceptance remain
separate.
