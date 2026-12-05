# Own retained physical owners — live SQL harness

The harness `tools/own-retained-physical-owners-sql.py` exercises independent
retained own-field addition and retirement of the five represented physical
reference-owner families. It reuses the bound SQL custody and recovery
helpers from the retained reference fixture runner. It performs no native
configuration source operation.

The selected source consists only of the pinned public Coverage descriptors,
an empty configuration scaffold and one synthetic Catalog reference target.
Each backend/profile has its own disposable database. Its rows and schema
contain two synthetic records per application relation (ten relations
including the reference target, route points, leading/displaced calculation
types and displacement numbers). Each field transition checks the complete
old and new relation census, standard/retained cells, indexes, DBNames,
XDTO, registry, canonical XML and ConfigDumpInfo identities. All five
additions occur independently before the five independent removals; an
optional Task anchor tests preserving a populated extant own field during
another addition and retirement. An actual shape change of the inverse
BusinessProcess point relation is a negative control.

The XDTO attestation removes/inserts only the exact own property wire line
at its measured position in the selected owner; every other XML byte and
property name is preserved. The registry attestation projects the complete
ordered records with class UUID bindings (not mutable numeric kind indices),
validates first-use class ordering, and checks the exact authored synonym
and flags. The stored NamesTables payload is byte-exact. The Config and
Params payload changes are bounded to the staged promotion and the typed
cache/epoch updates; the only admitted Files change is the exact measured
mobile version prepend. ConfigDumpInfo checks the full metadata identity,
parent and version-presence tuples and the stored generation's little-endian
UUID encoding, including unchanged generations of unrelated metadata.
Populating each test field assigns the two distinct existing Catalog
identities by owned row identity and compares all other rows/cells and the
catalog. MSSQL catalog verification covers the fields actually captured by
the existing census helper; it does not claim unobserved physical facts.

By default exact recovery and reapplication are checked for every
transition. The explicitly smaller `--recovery-scope representative` scope
instead checks calculation-chart addition and Task retirement recovery
while still performing every independent structural transition and repeat.
The receipt records which recovery operations actually ran.

Example (supply the actual clean sealed binary's full Git commit and SHA256):

```text
python -B tools/own-retained-physical-owners-sql.py --binary <bin/ibcmd-rs.exe> --binary-sha256 <sha256> --commit <commit> --fixtures <read-only-pinned-1c-fixtures> --backend all --same-owner --execute --confirm-owned-targets
```

Omit `--execute` for preflight. Only the already-bound F laboratory and SQL
custody helpers may be used. The source pin, binary and command executor
paths are checked before creating anything. The case receipt records the
disposable database and every discarded snapshot, intermediate source,
export and recovery artifact; the existing database cleanup proves absence
before the next case. An exact cleanup failure is not retried through a
broader enclosing directory.

Static checks (2026-12-05): Python AST parse, exact pinned source
generation and reversible independent edits on 8.3.27.2214 and 8.5.1.1529,
`python -B tools/test-own-retained-physical-owners-sql.py` (11 passed,
including negative mutations of XDTO, registry, ConfigDumpInfo, unrelated
service payloads, field mapping, PostgreSQL column definition and
permission-error absence).
No live SQL execution is asserted by this document. Live PASS requires
the sealed run's actual per-backend/profile receipts and cleanup verification.
