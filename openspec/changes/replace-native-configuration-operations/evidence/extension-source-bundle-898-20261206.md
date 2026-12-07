# Complete settled source bundles and modern File named export — #898

Exact reviewed integration base `771a440b6f780a996d25c543706079fa0269c8b7`.
Recover the complete local registry/bundle approach from `c7defb66f`,
`b24c518bf`, `6230f7409`, `0b1027bc1`, `7bf8d1981`, and `fae490dc0`,
using the newer protected CAS readers and Source publication path from
#891/#897 instead of a second bounded image or independent transaction.

Actual RED on the unchanged production route:

```text
cargo test --locked -p ibcmd-rs --test integration file_extension_export::all_file_extensions_match_independent_native_active_trees --no-default-features
```

0/1, `infobase config export all-extensions` unsupported. The tiny existing
public applied File fixture had been successfully prepared.

Actual File GREEN, `cargo test --locked -p ibcmd-rs --test integration
file_extension_export:: --no-default-features`: **19/19**. New tests include:

- The retained public 8.3.27 applied file: two named child trees match every
  independently retained native file hash; the entire DB and prior output
  remain unchanged on repetition/refusal.
- Prepared and mixed File states reject the complete bundle; an existing
  empty-repository fixture exports an actual empty directory.
- Own-created physical 8.5.1.1529 file with synthetic measured registry and
  multipart CAS. The registry envelope is copied from the retained public
  fixture, with only its CAS digest replaced; the on-disk storage is populated
  by the already-owned typed writer for this test, **not** by extension
  installation, activation, or a native tool. Saved clean-room CFE packed
  bodies and a measured 80501 manifest produce the exact five native tree
  files for modern named export (explicit and inferred) and the full bundle.
  Wrong dialect refuses; both physical DB and backup remain byte-identical
  after these read operations.
- All previous 16 File tests still pass, including 27 prepared and mixed
  named selection, case/trailing-name rules, corrupt physical receipts,
  own CFE save, and exact active registry output.

The shared base census reads complete physical headers and exact selected
descriptor payloads under the same descriptor/transaction. SQL independently
checks row counts and octet lengths of all headers; File binds exact name/part
headers and selected payload lengths to one held file descriptor. The full
logical versions inventory, declared closed descriptor graph and audited
reference-index conversion are checked once before writing any child.

Complete bundle admission registers all local active roots and portable
directory names; any nonlocal, pending, ambiguous or invalid peer refuses.
One child at a time is rendered with the Source policy and complete tree
witness; publication waits for every child and the backend's successful read
completion. The shared output custody verifies all child identities/contents
again before exclusive publication and preserves unbound replacement data.

Synthetic regressions:

- `cargo test --locked -p ibcmd-rs --lib dropin::extension_save --no-default-features`: 10/10. Two-profile PostgreSQL real synthetic wire cases publish two exact five-file child trees from one BEGIN/ONLY-lock/captured base graph, and refuse prepared data, a wrong base SELECT receipt, missing late peer and failed COMMIT. SQL Server uses the held-reader-compatible synthetic SqlClient, independent held row counts, exact base header/part and graph receipts on both profiles; missing late peer, malformed base, preparation and an owner late-refusal simulation never publish a prefix. Existing save and named PG cases remain green.
- `cargo test --locked -p ibcmd-rs --lib dropin::extension_bundle --no-default-features`: 5/5, portable directory names, complete inventory, late failure, unbound child preservation and nested content witness.
- `cargo test --locked -p ibcmd-rs --lib dropin::parse --no-default-features`: 33/33, new local directory route and rejected incompatible options.
- Existing routes: `mssql_extensions::inventory` 3/3, `dropin::extension_output` 3/3, `dropin::postgres_extension_export` 1/1, `dropin::extension_query` 2/2, `file_extension_export` root unit tests 2/2, and the actual CLI command inventory regression 1/1. `cargo clippy --locked -p ibcmd-dump --lib -- -D warnings` passed.
- Strict OpenSpec and physical-adapter policy guard passed. New shared base-reader scanner output is empty; existing guarded files gain no fingerprints. Only the required empty file membership is appended.

Selector parity with normal exports is also verified. The new regression
`settled_extension_bundle_resolves_platform_without_an_independent_probe`
failed first (configured 8.5.1 silently ignored by the File bundle's
previous `PlatformNeed::Given` path). File, PostgreSQL and SQL Server now
share the held-extension platform resolution used by the named File/PG
route: explicit selector, configured database, environment/global settings,
then the actual held image. No separate database probe is made when resolving
settings. The `infobase::tests` suite passes 30/30 with database-over-env,
env-only, explicit-over-configured, and no-selector regressions on all three
backends. The actual modern File CLI regression additionally supplies a
wrong database-configured dialect (refusal, no output), an explicit override,
and the correct configured dialect (exact expected child tree in both
successful cases). The complete File integration suite reruns 19/19,
and `dropin::extension_save` reruns 10/10 after this correction.

No native executable, real SQL connection, production data or extension
property/security operation participated in this increment's verification.
Live SQL and complete prepared-image export remain separate acceptance work.
