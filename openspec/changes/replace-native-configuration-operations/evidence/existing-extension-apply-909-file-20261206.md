# Existing ordinary File extension publication — #909

Exact base `af1cfd9c9b25d007dc595e9c58cc7ad8aa201d9a`, code
`a778a63c5d7544cefffa44a47e9a567f09362de8`, tree
`ebecf071528823306be23a07aa679be4017c26d9`.
This increment implements the shared nonstructural proof and the File
publication route. SQL activation is not enabled by this increment.

The RED test prepared two existing ordinary local extensions then requested
named File apply on the actual command handler without cluster/session
bindings. It failed with "extension writes require --cluster-id" (return
code -1), retaining the exact database and prior backup.

The exact checked candidate then passed the following commands:

| Scope | Receipt |
| --- | --- |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features ordinary_content_transition_matches_retained_native_registry_witnesses` | 1/1, exact independently retained native envelope bytes on 8.3.27.2214 and 8.5.1.1150 |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features existing_file_ordinary_activation_consumes_only_selected_stage` | 1/1, actual File 8.3.27.2214 and 8.5.1.1529; four selected active ordinary publications |
| `cargo test --locked -p ibcmd-filedb --lib` | 44/44 |
| `cargo clippy --locked -p ibcmd-filedb --lib -- -D warnings` | Passed |
| `cargo fmt --all -- --check`, staged diff and physical-adapter guard | Passed; baseline unchanged |
| OpenSpec validate `replace-native-configuration-operations --strict --no-interactive` | Valid |

The 27 case uses the tracked compact `extensions-8327/applied.1CD.gz`.
The 1529 case uses the independently retained 3,530,752-byte File image
provided through `IBCMD_TEST_903_FROZEN_85`, SHA-256
`be6b7623e6e806546347f9b1bd401de3ce5c92ccadda9ba7538e0326e4bb9234`.
Each original is read-only and unchanged. No native process is invoked.

An actual own two-peer prepared bundle is created for each profile:
27 ordinary module text and 1529 root Version. Apply exactly one active
peer, check complete retained CAS physical rows, immutable new CAS identity,
exact other peer stage and registry physical row bytes, selected registry
native records-object counter +1 and exact prior rowversion stamp,
unchanged other selected columns, actual calendar update clock, Config,
ConfigSave, Params, DBSchema and SchemaStorage, and other extension
lifecycle tables. The File writer verifies all private row/index postimages
and non-target pages before one replacement. The backup is exactly the
pre-apply file; repeating selected apply with the other peer still staged
leaves database and backup bytes identical. The remaining active peer then
applies alone, consuming its own namespace, with the complete own export
tree matching the authored bundle under the existing normalized source rule.
Malformed prepared manifest and protected report overlap refuse without
database or backup changes. The frozen 1529 inventory includes an unrelated
inactive entry, which is not activated or altered.

The File inputs contain complete hash-only CAS storage, not the independent
SQL-specific legacy service marker witness. No additional lifecycle marker
is fabricated. Existing property flags, registration state, licence and
security settings remain unchanged. The native SQL registry witnesses
establish a narrow ordinary content transition, not File/SQL native
runtime-equivalence or proof of structural/initial registration updates.
Inactive, distributed/managed, unknown profile, incomplete stage,
unrepresented content and structural asset changes remain unsupported.

No live SQL or native runtime/cache comparison was performed here. The
owned scratch test root is empty after every cycle, and the isolated
target is retained only for the next immediately planned SQL adapter
checks; it is removed on lane completion. No fixture copies are committed.
