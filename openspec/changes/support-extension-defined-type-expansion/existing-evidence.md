# Existing evidence inventory

The repository includes a native extension fixture for a widened adopted defined type (`tests/fixtures/external/adopted/widened/input.cfe`) and checks its exported properties in `tests/extension_adopted_properties.rs`. This proves the extension metadata representation; it does not establish database publication or dependent-field behavior.

`docs/apply/derived-caches.md` describes named type sets and explicitly refuses fields whose types are resolved through defined types. `docs/apply/restructuring.md` likewise records that defined-type field mapping and register index derivation are not generally reproduced. The existing extension-restructuring specification covers measured object additions, not defined-type expansion.

A read-only inspection of a disposable SQL infobase established one concrete shape: three dependent register fields are already composite references represented by a type marker, a type identifier and a reference identifier. Some fields participate in unique indexes and two of the registers contain existing rows. This is an observation of a pre-update state, not evidence that an update may leave schema or caches unchanged.

No before/after database pair demonstrating an adopted defined-type expansion has been located. Therefore the available evidence does not justify allowing publication. A validated transition requires additional permitted evidence covering the affected metadata, storage and runtime behavior.

## Upstream extension-update comparison (2026-12-04)

The inherited-storage preflight at `d991e26b4` validates adopted register and member identities and their existing base storage. Its extension transition classifier still has no `DefinedTypes` admission; an added or changed defined-type descriptor remains an unmodeled path and is refused. This preflight cannot by itself establish the effective expanded type set or its dependent cache behavior.

The defined-type graph expansion at `8427b8aa7` removes an arbitrary nesting limit in the restructuring engine and rejects cycles. It is relevant reusable graph machinery, not evidence that extending an adopted defined type can be published: it does not establish the extension update, dependent SQL storage, cache transitions or preservation of existing values. Neither observation justifies weakening the publication guard. These are historical commit references; inspect the current branch before adopting either change.
