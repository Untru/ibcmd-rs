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
Each main table and each section gets two deterministic populated records.
The two section rows share the same local key but have different owner IDs,
line values and string cells. The added unindexed `String(12)` field must
be empty. It verifies the exact composite key/index, physical type, all
retained values, complete nested serialized table-entry delta and rebuild
order, append-only DBNames allocation, full Registry insertion and XDTO
row property, unchanged unrelated service/nonservice state, source XML and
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

The test-first import failed before the runner existed. The completed
offline command passes 9/9 tests; AST and staged diff checks pass. Python
was run with `-B`, and no `tools/__pycache__`, temporary directories or
databases were created. Only the authored scripts/evidence remain. The
final offline run's F free bytes were 259,490,131,968 before and after,
and E 339,317,776,384 before and after. These are local test receipts, not
evidence of a candidate's live SQL acceptance.
