# Permanent native-free File Role Rights lifecycle test

`617f9c42f7279492f4f88396f986b3f1755f9dab` adds
`file_infobase::own_file_role_rights_change_preserves_native_dependency_and_unrelated_state`
on integrated product source `3b20beed3ca4d4aabf498145d50c172d31c46140`.
It uses the five-file public `corpus-role-object-rights/native` fixture
from the pinned `1c-fixtures` commit `bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf`.
The compact 2.21 fixture is stored under 8.5.1.1150; its actual tested
own runtime is 8.5.1.1529. The other case uses both the 8.3.27.2214
source and runtime. No platform executables are invoked.

For each profile, the CLI creates a fresh File base, imports/applies
the Role's initial rights, exports the baseline, edits precisely the Role
with a valid noncanonical standard-attribute Ref `View=false`, imports
and applies the staged configuration. The test proves:

- the staged compressed body contains the measured dependent View/Edit
  false pair and the active preimage differs;
- exact physical promotion of every ConfigSave part and cleared stage,
  unchanged unrelated Config payloads and all nonservice table records,
  catalog definitions, 16 SI payloads with renewed epoch, untouched
  unrelated Params/Files and preserved previous mobile-version history;
- byte-exact expected canonical Rights.xml including `Edit=false`,
  and all unrelated export files unchanged except generation metadata;
- repeated apply leaves both the complete File image and its backup
  byte-identical;
- an unbound, malformed Rights target refuses import, leaves both
  the complete File image and backup unchanged, and creates no stage.

Command:

```text
cargo test --locked -p ibcmd-rs --test integration file_infobase::own_file_role_rights_change_preserves_native_dependency_and_unrelated_state --no-default-features
```

Final committed test run: **1 passed, 0 failed** (both profile cases inside;
589 other tests filtered), execution 5.94 seconds. Log SHA-256
`D0B45666F96FF1FC5089C87A93794D17A31A9370563E17F8020291C2AA311557`.
Debug CLI executable SHA-256
`12BC3154897943461DC284604C5E04F4C990B6494C288A0FBE15BE9138DD378B`.
The ordinary debug test build does not embed a sealed commit (`build-info`
commit/dirty are null); it is a test of the stated source branch, not the
release-candidate build seal. The test uses ordinary isolated temporary
directories and cleans them on drop. No new F laboratory output was made.

This closes the permanent own File CLI regression for the measured existing
Role body case. It is not a native same-stage structural membership or SQL
executor oracle. The independent native raw/canonical replay remains the
separate gated companion in [revision 2 plan](role-existing-file-replay-plan-20261203.md).
