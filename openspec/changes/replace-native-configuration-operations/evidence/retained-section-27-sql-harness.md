# Retained ordinary tabular-part field — 27 live SQL harness (#817)

This is a test harness for the measured S1-E operation, not a new
allocator or production capability. `docs/apply/restructuring.md` section
12.14 (native 8.3.27.2214 e3/e6 controls) establishes that adding an
Attribute to a retained Catalog/Document tabular section rebuilds every
table of the owner, allocates one append-only Fld, retains the section and
line allocations, and changes Registry/XDTO and the service epoch without
changing NamesTables or the generated-type index. Section deletion, other
types, broader composition and 1529 allocation are explicitly out of scope.

`tools/own-retained-section-field-sql.py` builds two minimal synthetic
owners with one section each from the pinned public Coverage descriptors.
Each main table gets two deterministic populated records. Each section gets
three: two share the same local key but have different owner IDs, and the
third repeats one owner with a distinct local key. All have independently
bound line values and string cells. Both components of the composite key
are required for seed readback and migration comparison. The added
unindexed `String(12)` field must be empty. It verifies the exact composite
key/index (including PostgreSQL unique clustered non-primary state), physical type, all
retained values, complete nested serialized table-entry delta and rebuild
order, append-only DBNames allocation, full Registry insertion and XDTO
row property with its in-scope XML Schema namespace, unchanged unrelated service/nonservice state, source XML and
all ConfigDumpInfo identities/generations. Subsequent apply must be a no-op;
the recovered exact staged preimage is independently reapplied.

The strict owned SQL custody, recovery and cleanup helper is reused from
the existing physical-owner harness. The selected fixture gitlink and its
read-only checkout, candidate commit/hash, SQL helper identity and reserve
are checked before creation. No platform source import/export is used.
Every owned database and disposable artifact is cleaned and checked absent
after its case; an unconfirmed cleanup or refusal stops the queue.

```text
python -B tools/own-retained-section-field-sql.py --binary <sealed-ibcmd-rs.exe> --binary-sha256 <sha256> --commit <git-commit> --fixtures <read-only-pinned-1c-fixtures> --backend all --execute --confirm-owned-targets
```

Without `--execute` this is read-only preflight. Run only one case per
backend at once; all live database artifacts belong to the F lab.

Offline evidence is separate from the live matrix. The in-memory suite
`tools/test-own-retained-section-field-sql.py` validates the independent
source generation, schema projection, exact composite rows, registry and
XDTO insertion, CDI semantics, index/type drift and owned seed name
refusals without creating databases or temp trees. When the checkout has
an uninitialized fixture submodule, point `IBCMD_SECTION_FIXTURES` at an
existing pinned read-only fixture checkout. No actual SQL or public CLI
execution is asserted by this document yet.

The test-first import failed before the runner existed. The initial
offline command passed 9/9 tests; AST and staged diff checks passed. Python
was run with `-B`, and no `tools/__pycache__`, temporary directories or
databases were created. Only the authored scripts/evidence remain. The
final offline run's F free bytes were 259,490,131,968 before and after,
and E 339,317,776,384 before and after. Independent review then identified
unbound QName acceptance, insufficient composite seed/readback cardinality,
missing PostgreSQL index clustering/primary checks and a seed timestamp
wrapper mismatch. The expanded tests failed first (including both the
unbound QName and insufficient seed cardinality), then passed 12/12.
MSSQL seed timestamps now match the pinned helper's `{datetime: ...}`
representation including all seven zero fractional digits; the helper's
numeric values are ordinary JSON numbers, not an invented wrapper.
The correction run created no cache/temporary files or databases (Python
`-B`); free F bytes before/after 264,191,553,536 / 264,237,076,480 and E
339,316,457,472 / 339,316,457,472. These are local test receipts, not
evidence of a candidate's live SQL acceptance.

## Live MSSQL 8.3.27.2214 (2026-12-05)

The original sealed build `b958f5af57670f8aa6c01e89a2a8640b858504c5`,
SHA-256 `f954758062e016bdab7eaca3d09ec60f0450a5b68a42f0761041d1b3b9196943`,
and runner `7f9835ee522094b0cd57b5b9992399ddb9a4e318f6499d0adc4bc01086c8ba3e`
completed both measured Catalog and Document retained-section additions,
with all three populated rows per section, complete composite identities,
types, schema and metadata/source readback, no-op repeat and exact
staged restore/reapplication. 181 subprocess steps; no native process.
Immutable manifest `own-retained-section-sql-0439aa8958c04fb7b8807e813e724b60/manifest.json`
SHA-256 `44797a99d5ed43ae5d4e03621750a8da8a4d2ed8f11f1d022db433fde17202d9`,
case `d873da8f62cbbd4f8ac347ab27b6ab5ae988701e7a55c64016e8d9052c9afeb7`.
The 64 MiB DB was dropped and its absence verified; 43 cycle cleanups
removed 10,893,304 bytes, plus 3,106,351 bytes discarded snapshots and
11,301 bytes final scratch. Only 100,167 bytes compact case logs remain,
no directories. PostgreSQL, broader variants and 1529 are not inferred.

The PostgreSQL route now shares the reviewed retained-generation lifecycle
from the physical-owner harness: bind the exact original artifact before
readback, recover it and verify namespace absence before removing it,
bind the distinct replay artifact immediately after apply, then perform
own `postgres-config-finalize` with exact public-state and namespace-absence
proof before the following section. This keeps automatic successor-chain
support distinct. Test-first mocked section transition failed on the
previous unbound recovery path, then the complete offline suite passed
13/13. No MSSQL algorithm changed; the live PostgreSQL run is pending.

The corrected PostgreSQL 8.3.27.2214 run now passed both Catalog and
Document cases (three populated part rows each, preserved composite keys,
typed new column, full source/schema/registry, exact recovery/replay and
two explicit finalizations). Manifest
`own-retained-section-sql-b7be64c133174d2a867794a2cc65307b/manifest.json`,
SHA-256 `8b1aa0c16111d47b1e9a05c09440020d7b94aa7e6766edbf8eebcae135155193`,
case `aad629db9ff4097d2e976f6a9f68e5b17a96d07e341b4081c437af3412090c27`.
98.55 seconds, zero native calls; the 11,482,815-byte owned DB and its
directory were verified absent, 13 cleanups 7,597,281 bytes plus 9,581,659
discarded snapshots, final scratch complete, no retained disposable
directories. This covers the measured 27 S1-E subset on both SQL engines;
removal, other field types and 1529 remain separate.
