# Configuration DefaultRoles storage pair — 2026-12-03

## Frozen native controls

Reused the successful six-case native `initial-role-first-apply` manifest
SHA-256 `ffe301d03a7b96cc4fae7baf14b7f43cbb329142929a3c5f39b4fd5fa8668b02`.
The four relevant readback JSONs were checked against their exact manifest
hashes before inspecting the root. For each, identify the Configuration
and Role UUIDs from the retained generated source descriptors, concatenate
the sorted CONFIG parts of the declared Configuration, inflate raw DEFLATE,
and traverse the native root properties path. Check the reference list and
the redundant first identity exactly; preserve the rest of the witness.

| Native runtime | Source control | Tuple tag / arity | Ordered default Roles | Root plaintext SHA-256 |
| --- | --- | --- | ---: | --- |
| 8.3.27.2214 | rights-role | 68 / 61 | 0 | `93b5bfb633789bccbd9554f3181173e04cedc675a2e913e444031747c2046442` |
| 8.3.27.2214 | default-role | 68 / 61 | 1 | `f7e83f2b5507ca5abc19636be8ba1eb89b5f47204894ea70401d4de31d39ac71` |
| 8.5.1.1529 | rights-role | 76 / 77 | 0 | `48fc28e41a5f9946051a8cc8c1b31ef725fc95ac6f5243970f98f61820d62cb3` |
| 8.5.1.1529 | default-role | 76 / 77 | 1 | `87599ce3d0dab1f2c139ce740b01d7a85074323d49d343b03f6c8172fe4546e3` |

All four controls independently verified the two exact coordinates. The
first field is nil for no default and otherwise the first declared Role
UUID. The list opens with `{0,count}` and contains ordered design-time
references `{"#",class,{1,uuid}}`. The exporter and existing full descriptor
writer already consume/produce this same native pair. No native process,
new database or laboratory write was needed for this comparison.

These are initial-state controls; they do not prove the active security
transition when an existing role assignment or membership changes.

## Failing-first compiler and source patch

At the test-only commit `84ddb8136`, run:

```text
cargo test --locked -p ibcmd-compiler --lib default_role
```

Both tests failed correctly: the stored first Role field was the nil UUID
despite a nonempty ordered default list (typed first publication), and the
existing source patch retained nil instead of the newly selected first
Role. After the correction both tests passed. The same two tests then
passed with additional controls for duplicated Role names and UUIDs,
wrong or missing declared targets, malformed XML and malformed stored
first-identity/count preimages. All unrelated property trees are equal;
clearing the edited list restores the original complete root tree. Both
Bounded and Source typed compilation produce the ordered pair.

The physical-adapter policy guard passed with exactly one added empty file
scope; the 458 previous baseline records are structurally unchanged. The
existing portable source-name validator is reused, not a role-specific
path restriction. Full metadata-blob library regression: 239/239 passed;
metadata-model root and root-adjacent roundtrip tests: 10/10 passed.
Clippy (`--all-targets -- -D warnings`) for compiler, metadata-blob, schema
and metadata-model passed; physical-adapter self-tests passed.

The pre-patch public debug executable (SHA-256
`4ad1bb004d2d6dd5c041d83ca2dc78a9cc033fc54696ec32bb12d17e625b71ad`,
built in the previous `b27a5cf53` working checkout without embedded commit)
also reproduced the regression on each exact runtime. In a disposable test
scratch directory, create the compact `corpus-role-object-rights` File base,
import with its sole Role in DefaultRoles, apply, then clear the list in
the original XML. On both 8.3.27.2214 and 8.5.1.1529 create/import/apply
exited 0; each settled database occupied 3,579,904 bytes. The next import
refused `the loaded file does not export back to the edited tree ...
Configuration.xml` and left the active database byte-identical. The process
PATH was empty and tool/platform environment selectors absent, and the
small test directories were removed automatically. This is a candidate
failing-first witness, not a new independent native measurement.

## Integrated candidate File source stage

At `394cfbd62` the following actual CLI regression passed (1/1; 3.56s):

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::default_role_source_stage_clears_the_pair_and_removes_the_bound_role
```

On both exact runtime profiles, first publication of the disposable compact
fixture with its bound default Role succeeds without native tools. The
active root has the exact ordered reference and redundant UUID. Clearing
the list through actual File source intake writes a nil/empty pair and
retains every other property. Removing the now-unreferenced Role descriptor
and Rights body produces a complete CF → XML readback with no missing or
extra source files and the original CF unchanged. Actual File staging
includes the Role descriptor and body in `deleted`, while active CONFIG,
PARAMS, FILES and every other table's rows remain unchanged. A dangling
default reference after removal is refused without changing the valid stage
or backup. The permanent regression covers exactly these two profiles.

Existing application of a structural/default-role change, populated-user
security lifecycle, live SQL and the full combined check remain separate
verification steps; this result is source preparation, not native
structural apply equivalence.
