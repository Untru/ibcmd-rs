# Integrated ordinary extension publication — #909, #840

2026-12-06. Tested the clean integrated candidate
`744846c75d890b508dfb44f5b7d069bd19ef4b77`, tree
`2a778b614c5b4fde3929a6fff77bb1ad8fceb105`.
The earlier scoped File and MSSQL evidence remains applicable; this run
adds real disposable MSSQL execution for the same ordinary existing cohort,
not installation or runtime-platform equivalence.

## Regression and build receipts

| Exact check | Outcome |
| --- | --- |
| On `8cbddadce855eb465a07e5ac349100118230779c`: `cargo test --locked -p ibcmd-restructure --lib fresh_namespace_refuses_ambiguous_retained_mapping_identities` | RED, 0/1: allocation incorrectly succeeded, `extension.rs:1030` |
| On `ac396aded1f98ee81700b54a740f2cd3426c2335`: `cargo test --locked -p ibcmd-rs --lib --no-default-features exact_1529_identical_preparation_with_legacy_marker_refuses_without_writes` | RED, 0/1: apply incorrectly succeeded, `mssql_activation_tests.rs:708` |
| Final candidate: same namespace test | GREEN, 1/1 |
| Final candidate: `cargo test --locked -p ibcmd-rs --lib --no-default-features first_extension_namespace_refuses_unclassified_ledger_identity` | GREEN, 1/1 |
| Final candidate: `cargo test --locked -p ibcmd-rs --lib --no-default-features dropin::extension_bundle_import::` | GREEN, 10/10 (including marker regression, actual File 27/1529 and synthetic held SQL tests) |
| Final candidate: `cargo test --locked -p ibcmd-rs --lib --no-default-features mssql_extensions::update::tests::` | GREEN, 4/4 |
| `cargo build --locked -p ibcmd-rs --bin ibcmd-rs --no-default-features` | Passed; v0.9.0, 132,245,504 B, SHA-256 `1468b30715fdf08d8f18293f2b7e1087c8060a566bed5211081458d19ab5958e` |

The File 1529 frozen control remained unchanged, SHA-256
`be6b7623e6e806546347f9b1bd401de3ce5c92ccadda9ba7538e0326e4bb9234`.
Every test cycle removed its test temporary data; the unique Cargo cache
was retained only for the immediately following checks. No native executable,
platform oracle, user database, credential change, or actual platform
authorization/licensing operation was used.

## Live disposable SQL Server matrix

Used the existing sealed **synthetic** three-extension graph (the same
fixture as the #902 property and #903 stage evidence). Each cycle starts
with the own `infobase create` command and two verified empty fixture
relations, and seeds only those relations with three registry records and
nine exact CAS records. All later writes and source operations are own CLI
calls with isolated empty settings and `PATH` empty. SQLCMD is only a
local fixture-seed, read-only independent receipt and cleanup tool, not
the product writer. The two selected, already active ordinary extensions
receive a source Version change to `1.0.907`. No native first install is
simulated; no proprietary marker is seeded to force success.

| Exact profile | Selected publications | Stage rows consumed per peer | New CAS rows per peer | Selected final marker | Re-export and repeated apply |
| --- | ---: | ---: | ---: | --- | --- |
| 8.3.27.2214 | 2/2 | 3 | 3 (2 content + 1 empty marker) | Exact empty `dbStruFinal<namespace>` | Exact source files excluding `ConfigDumpInfo.xml`; repeat unchanged |
| 8.5.1.1529 | 2/2 | 3 | 2 (content only) | No legacy marker | Exact source files excluding `ConfigDumpInfo.xml`; repeat unchanged |

For both peers on both builds, the held-registry physical ID independently
determines the namespace. The consumed key set is exactly the selected
`<namespace>__` prefix. Every consumed packed value has its `DataSize`,
`Attributes` and part checked, and every corresponding active SHA-1 CAS
key has the identical packed bytes, size, attributes and part. All prior
CAS records remain byte-for-byte unchanged, the newly inserted key set is
exactly the independently computed selected digest set minus prior keys
(plus the exact empty marker on 27), and the complete nonselected stage
rows remain unchanged until their own publication. Registry checks verify
selected root digest, source Version, previous epoch and a new rowversion;
all peers and retained properties are unchanged. The whole unrelated
service/schema state is fingerprinted before and after each publication.
After the second peer there are zero prepared rows. Repeat apply with no
stage preserves the whole state. Named export after each publication
returns exactly the expected selected authored source, excluding only the
generated dump-info file.

The same cycles also passed the previous list, info, named/bundle export,
CFE save/load, property API repeated-state, bundle staging and expected
unsupported-state refusal checks. These scoped controls are not a claim
of safe-mode/security-profile administration of any real installation.

## Independent receipt harness correction

The original local #902 harness SHA-256 was
`1e02ef33ae76435afca8c7901c8f7801f2ce86b87d9b936319eeaaff0fc99e7b`.
Its first 27 run reached the valid two-peer stage but failed **before
apply** when a top-level `FOR JSON` emitted several SQLCMD records and a
separator split a JSON value. The first scalar-projection retry failed on
the empty registry before seed because SQL Server returns `NULL` for an
empty scalar JSON result. Both disposable databases and scratch were
removed immediately; neither failure was a candidate apply failure.

The harness copy (not the product or original shared harness) was corrected
to use one read-only scalar JSON result:

```sql
SELECT COALESCE((SELECT * FROM dbo.[ConfigCASSave]
 ORDER BY FileName, PartNo FOR JSON PATH, INCLUDE_NULL_VALUES), N'[]');
```

The same projection is used for ConfigCAS and the registry (ordered by
`_IDRRef`). Additional exact key and content checks described above were
added; none of the previous assertions were removed. The successful copy
SHA-256 is `98572e682328c91b82de8964df90c9720d0cd2e48d75ba4b2ad2855d60622065`.
It runs the same `--backend MSSQL --profile <exact build> --binary <own
binary> --sha <above SHA-256> --stage --apply` for each profile. The two
existing witness helper hashes are
`c8a5e779e39b1699dccb13efcd12d6ca239977e9bba0210940a3b99b6b127419`
and `d21fef7c3bd0d8738a371f2fadeb9dc0555b7291ea8c492f5446092e5c9dafb1`.

## Per-cycle live cleanup

Each DB was randomly named, proven absent before creation, identity-bound,
and verified absent after its normal drop with both storage files verified
absent. The uniquely owned corresponding scratch directory was verified
absent after removal. Sizes and available byte counts came from the
harness itself (C/D/E/F order; other agents were active concurrently).

| Cycle | Disposable DB suffix | DB file bytes / files | Scratch bytes | Free before (C/D/E/F) | Free after (C/D/E/F) |
| --- | --- | --- | --- | --- | --- |
| 27, incomplete JSON receipt | `1705cb6b621d` | 16,777,216 / 2 | 132,290,373 | 24602775552 / 33262780416 / 270689472512 / 248344895488 | 24602583040 / 33262780416 / 270689472512 / 248344612864 |
| 27, empty scalar receipt | `d10d9a6e4a17` | 16,777,216 / 2 | 132,245,504 | 24604667904 / 33262780416 / 270689447936 / 248344653824 | 24604581888 / 33262780416 / 270689447936 / 248344645632 |
| 27, passed | `5fb9c52c20fc` | 16,777,216 / 2 | 132,300,303 | 24604131328 / 33262780416 / 270689447936 / 248344518656 | 24602652672 / 33262780416 / 270689447936 / 248469663744 |
| 1529, passed | `61d3bc1356bc` | 16,777,216 / 2 | 132,301,455 | 24601968640 / 33262780416 / 270689447936 / 248503300096 | 24598650880 / 33262780416 / 270689447936 / 248336515072 |

## Remaining scope

These two live MSSQL cells prove ordinary selected existing publication
and repeat of the verified synthetic graph on the exact builds. They do
not prove arbitrary structural/adoption changes, first installation,
native runtime/session-cache equivalence, or PostgreSQL selected existing
activation. The latter remains explicitly refused before mutation pending
an independent measured publication lifecycle. Full integrated CI and
another agent's independent review are separate from these targeted
receipts.
