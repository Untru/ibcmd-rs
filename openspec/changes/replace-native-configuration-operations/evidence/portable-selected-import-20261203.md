# File/PostgreSQL selected import implementation (2026-12-03)

Before the change, the exact `45a93d336` candidate with PATH empty refused
`infobase config import files --partial --db-path=...` on the existing compact
file fixture, exit 1, with the database hash unchanged. The new CLI regression
stages a single module without its descriptor, stages a descriptor from a
sparse folder afterwards, preserves the prior module and unrelated language,
then applies the result and verifies that CONFIGSAVE drains and repeated apply
does not change the file. It uses an unnamed XML dialect to exercise the stored
shape selection. Missing partial input and an outside path leave the entire
database byte-identical. Whole root selection also refuses an incomplete
prior stage rather than silently discarding it.

Initial verified commands (using the exact pinned fixture submodule):

```text
cargo test --locked -p ibcmd-module-blob deleted::tests::
cargo test --locked -p ibcmd-dump --lib effective_stage_tests
cargo test --locked -p ibcmd-rs --test integration import_files:: --no-default-features
cargo test --locked -p ibcmd-rs --lib file_infobase::native_files::tests --no-default-features
```

Parser regression: 1 passed; effective-stage regressions: 2 passed;
selected-file integration: 5 passed; pure path/owner selection: 3 passed.
The effective-stage tests include alternate encoding of the zero deleted list,
exact physical removal accumulation, and refusal for unknown, duplicate,
missing or conflicting rows. PostgreSQL uses one existing configuration lock,
transactional COPY, exact part/header readback, and final held-source
revalidation before commit.

Independent native File/PostgreSQL matrix, nested metadata removal and exact
native partial-stage row/header parity are separate outstanding verification
items; these unit/CLI tests do not prove them alone.
