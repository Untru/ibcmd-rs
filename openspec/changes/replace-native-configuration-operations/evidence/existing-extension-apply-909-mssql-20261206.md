# Ordinary existing MSSQL extension publication — #909

Shared File predecessor `f97ae4889479f9016b154dbde27fe922b80f6c75`.
Exact MSSQL implementation `b364417831a5cb39266f39c9fc6f4667c893bb2c`,
tree `71f6b068576970aabff72c1b80a7844d74aa331d`.

## Recovered measured scope

The existing native 27 publication witness (#578/#582, tracked under
`tests/fixtures/native-evidence/extension-apply-83272214`) records the
ordinary content-addressed CAS insertion, selected registry digest,
prior rowversion and source Version, exact selected prepared consumption
and empty final-marker lifecycle in ConfigCAS. The 8.5.1.1529 probe in
`openspec/changes/enable-extension-apply-851150/evidence/native-publication-851529.md`
records the measured ordinary Version update, 80501 manifest, exact digest
and prior epoch, with new CAS content and no new marker.
The separate 1150 legacy marker refresh rule is not extrapolated to 1529.

The direct route validates the complete held ordinary registry and
active/selected/peer stage graph using the same source proof as File. The
writer then binds the original complete physical CAS, prepared and registry
rows, catalog relation identities, date offset and unchanged service/schema
receipt under one dedicated held precommit transaction. It uses the
existing ordinary catalog and exact table/constraint, trigger, dependency
and index checks. No RAS exemptions or other target SQL sessions are
admitted. Typed parameterized CAS insertion, exact binary selected
filename deletion and selected rowversion/previous-blob-bound registry
update require exact OUTPUT receipts; compare the entire postimage before
the shared commit guard. Retained CAS payloads are shared within the
preimage/postimage comparison rather than cloned with every planned row.

Only 27 may create or refresh an exact empty marker of the real selected
registry identity. Unknown/malformed markers refuse; the existing #903
stage reader recognizes a known empty marker only when bound to one of its
complete registry rows. Other marker rows remain unchanged. On 1529,
a selected legacy marker with an actual generation change refuses before
the first write. A marker-free ordinary transition creates no marker.
An identical selected stage consumes only its own namespace without
changing CAS or registry. No selected stage is a no-op.

No installation, other extension state, structural/adoption changes,
security settings or authorization is generated or changed. There is no
independent PostgreSQL existing-content-publication lifecycle witness
in the retained history (notably marker existence/policy and actual
registry activation clock/epoch). Therefore that direct apply route
explicitly refuses without mutation instead of copying the SQL Server rule.

## Verification

The synthetic dedicated callback test with the 27 marker insertion
temporarily reverted failed on its first required marker assertion
(actual absent, expected present). Restoring the measured rule passed.
The four-profile/marker × ten-fault matrix exercises 40 coordinates:
three admitted successful marker states and 37 explicitly refused or
unconfirmed-completion outcomes, including wrong session/census/layout,
row receipt, whole postimage and uncertain COMMIT. Injected pre-write
refusals have zero DML, and a rollback cannot commit the synthetic pending
state. Separate controls verify marker ownership, immutable CAS collision
refusal before DML, and exact identical-stage cleanup in both profiles.
These are in-memory transport fixtures, **not a fabricated native database
seed** and not live SQL execution.

| Exact local check | Receipt |
| --- | --- |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features dropin::extension_bundle_import::mssql::` | 4/4, including the prior #903 stage transport |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features dropin::extension_update::sql::tests::` | 2/2 |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features mssql_extensions::update::tests::` | 4/4, including exact historical registry bytes |
| `cargo test --locked -p ibcmd-rs --lib --no-default-features existing_file_ordinary_activation_consumes_only_selected_stage` | 1/1, both actual File profiles with external frozen control and complete peer consumption |
| Root lib compile, fmt, physical-adapter policy, strict OpenSpec | Passed; baseline unchanged |

Actual MSSQL execution and native runtime/session cache-equivalence remain
separate acceptance evidence. All currently performed SQL operations were
synthetic. No native executable or real SQL mutation was performed.
