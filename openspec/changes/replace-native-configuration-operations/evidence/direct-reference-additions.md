# Direct reference attribute additions — portable planner and File evidence

The native two-profile PostgreSQL field/cache/default cohort is measured in
the immutable raw-field evidence manifest (SHA-256
`51c75758ff61e477d04724c0d0b31de1bbaa4d7d3212dd0a93cd3093422c7810`).
The profile-specific native result is a single `R,0,0,Reference53,3`
entry and an empty 16-byte reference. The corresponding XDTO property
names the target configuration Ref type.

The permanent generated File case initially failed during shared S1
admission at `CovReference`: the old primitive-only mapper rejected the
configuration-generated type. The genuine runtime RED log SHA-256 is
`9e0c972f25fb9c19723edb9f832c95394ec3a5415fddd5d74358ebb28e3d94d7`.

The corrected case applies the measured direct reference through the common
planner, verifies exact `DBSchema` type entry and XDTO property, preserved
old non-version values, Binary(16) all-zero new value, physical index checks,
the original byte-exact backup, closed stage and byte-identical repeat.
It exercises both a self-reference and a separately declared catalog target
on 8.3.27 and 8.5.1. Two separate inconsistent NamesTables controls per
profile (duplicate type binding and inconsistent table identity) refuse
before publication, preserving the exact original file and previous backup.

| Command | Result | Log SHA-256 |
| --- | --- | --- |
| `cargo test --locked -j1 -p ibcmd-config-apply --lib file_apply::structural::tests::` | 10 passed | `82b65fd367a027006fa1654830af077d1be53ecfb2b7dc44b8d6dd3e0a6dcf05` |
| `cargo test --locked -j1 -p ibcmd-restructure-engine -p ibcmd-config-apply --lib` | 444 passed, 10 existing ignored | `6820461bcb38debd8cd18945640da5932089e00264b09743ffc2fc1425f09c64` |
| `cargo clippy --locked -j1 -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings` | PASS | `59a846b54c6e890001bd6c50bd215c3b2f4386bb6e3acff010b99ca67c05d93a` |
| Physical-adapter policy | PASS | Three exact reviewed-for-integration protocol inventory entries in one new file; all previous baseline records/counts unchanged |

The new file's policy entries govern the measured Catalog/Document target
family, schema-owned generated `Ref` category and field type `R`; none matches
an application object or uses a physical record slot offset. Independent
review and actual PostgreSQL/MSSQL publication, recovery and native comparison
are still required. Composite, new-target-in-the-same-stage, section attribute
and unmeasured target family variants remain open. This evidence does not
complete task 3b2b2 or issue #817.

### Graph-wide identity recheck

The complete active and staged descriptor inventories are indexed once by
parsed native-wire UUID. The traversal uses the existing root and owned-object
name routes, including embedded children and separately stored owned rows;
unclassified descriptor rows and duplicated ownership are not silently
discarded. The target's full generated Ref type/value pair must be unique
against every metadata identity and every generated type/value occurrence
in both images, and the two pairs must be identical. The independent physical
NamesTables/DBNames/DBSchema and ObjectFacts checks are still required.

The actual File regression adds a direct attribute while another valid test
catalog's unrelated generated identity is inconsistent in both images, with
the physical cache unchanged. The previous planner returned a successful
restructure. The new test covers both type/value identity conflicts across
both profiles and verifies the original complete file and previous backup
remain byte-identical on refusal. Existing positive direct-reference cases
still pass.

| Focused verification | Result | Log SHA-256 |
| --- | --- | --- |
| Actual File regression on the predecessor | RED, incorrectly admitted | `75d3c9cd579fa170d38e94c54025b0c662cba3d7efe4ad1ac8faea9e4ba2ad33` |
| Both affected crate libraries | 445 passed, 10 existing opt-ins ignored | `928b8535ba27d123a0d5a161e00ae861ea3153ae53b213f93976dc7067a34fb0` |
| Both crates' all-target Clippy | PASS | `1f232f9b897ca1d4f4125aa72cd257656968c60beb518917c8502f9aa5abc6c6` |
| Physical-adapter policy | PASS, zero additional baseline changes | `b40fcc951a5cd09672416afd034906ff4743c8939439c8b6071ca166f47e6d07` |

### Strict owned descriptor census

Publication now uses the same schema-owned group classes as the exporter,
but requires complete declared counts and wire UUID identities in each known
group rather than silently omitting a partially represented group. The strict
traversal uses a dynamic work list and semantic class IDs; the existing
tolerant route remains unchanged for well-formed data, sharing checked count
framing. An actual File regression with an incomplete known owned collection
previously admitted the unrelated direct reference change (RED
`86b1446f21b796a40c81d5a4414689ac351e5da8c8a2497a0f119dd3b0d4ab79`);
it now refuses on both profiles without modifying the original file or the
previous backup. All 535 affected library tests passed, 10 existing opt-ins
ignored (`de3c89ff74f61f74131831ea6d6fd5a8e1cb576fed6db2a0ea17c7b41133f8e1`),
all-target Clippy passed (`fa636161c3a37329bd43b20c08f8571f515e83d9ab9931b04a140eb922947b15`),
and policy passed with zero baseline changes.

Independent read-only graph census of the previously retained full native
public Coverage infobases (no writing, no native executable in the reader):

| Platform | Complete descriptor rows | Metadata identities | Generated identities | Log SHA-256 |
| --- | ---: | ---: | ---: | --- |
| 8.3.27.2214 | 1454 | 1517 | 3024 | `ac6a230e0328738edc5562aba9c929632c8d213a631c50947468fc12163f5d75` |
| 8.5.1.1529 | 2345 | 2411 | 3160 | `990af2a033b44ddd7b75993cddb4f61efc35a3b9825db49c84cb56223abab4d8` |

Both complete graph checks pass, with no missing or unclassified descriptor
row. The retained applied 1CD hashes still match their immutable original
native manifest (`d45ba813935dcceca1b7e896b3d0a5006047c420d4a9fdf9ca6ca02ed8105049`,
`266a66b27662cc142b375168b1813d52fca2de70df6fbbca0d7cb97f8ea7d57d`).
This is graph-census evidence, not a full apply of that configuration.
