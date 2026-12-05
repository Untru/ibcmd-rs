# Existing evidence inventory

The repository includes a native extension fixture for a widened adopted defined type (`tests/fixtures/external/adopted/widened/input.cfe`) and checks its exported properties in `tests/extension_adopted_properties.rs`. This proves the extension metadata representation; it does not establish database publication or dependent-field behavior.

`docs/apply/derived-caches.md` describes named type sets and explicitly refuses fields whose types are resolved through defined types. `docs/apply/restructuring.md` likewise records that defined-type field mapping and register index derivation are not generally reproduced. The existing extension-restructuring specification covers measured object additions, not defined-type expansion.

A read-only inspection of a disposable SQL infobase established one concrete shape: three dependent register fields are already composite references represented by a type marker, a type identifier and a reference identifier. Some fields participate in unique indexes and two of the registers contain existing rows. This is an observation of a pre-update state, not evidence that an update may leave schema or caches unchanged.

The first read-only inventory did not establish a before/after transition. The application observation below records the physical mapping change. Publication still requires verification of the affected data, service records and runtime behavior.

## Upstream extension-update comparison (2026-12-04)

The inherited-storage preflight at `d991e26b4` validates adopted register and member identities and their existing base storage. Its extension transition classifier still has no `DefinedTypes` admission; an added or changed defined-type descriptor remains an unmodeled path and is refused. This preflight cannot by itself establish the effective expanded type set or its dependent cache behavior.

The defined-type graph expansion at `8427b8aa7` removes an arbitrary nesting limit in the restructuring engine and rejects cycles. It is relevant reusable graph machinery, not evidence that extending an adopted defined type can be published: it does not establish the extension update, dependent SQL storage, cache transitions or preservation of existing values. Neither observation justifies weakening the publication guard. These are historical commit references; inspect the current branch before adopting either change.

## Observed application to a disposable SQL copy (8.3.27.2214)

Applying the ready binary extension through the platform confirmed an active additive reference member. The platform reported the adopted defined type and three dependent information registers as modified. Each dependent base table retained its name and column definition, and a corresponding table with the extension suffix `X1` appeared with its own columns and indexes. The extension schema row (ID 1) changed, and the main schema row did not. The `DBNames` parameters remained unchanged. Extension restructure records changed or appeared, including records outside the original target extension's registry identity. The active roots of the other installed extensions were unchanged.

A repeat on a fresh copy compared the complete row multisets across the old and new physical mappings. All 1,034 existing rows moved to the three suffixed tables, with per-table counts of 23, 1,011 and 0 and identical hashes before and after the move. The two populated unsuffixed tables had no rows after apply. The new tables retain the reference storage components and both unique index key sequences, with suffixed index names. Creating empty tables is therefore insufficient. The transfer must preserve all existing typed values and must switch the physical routing in the same guarded transaction.

The run used a complete extension, so unrelated service changes in the same apply cannot be attributed to the type delta from this evidence alone. The existing own-object planner copies an existing extension table to a replacement extension table. This case moves rows from a base table to a new extension table and requires a distinct plan. A clean-room reproduction must isolate the type delta and derive the affected schema and restructure records before publishing. Runtime validation must read the retained references and write a reference to the new member through the effective type.
