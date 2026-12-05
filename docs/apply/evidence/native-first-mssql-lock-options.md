# SQL Server first-publication lock options (#817)

Measurement date: 2026-12-03. The native executable is used only as an
independent reference; every candidate lifecycle and recovery below uses
ibcmd-rs and SQL Server directly.

## Physical reference and measured trigger

Full current Coverage uses the public fixture commit
`5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`. The four native SQL references
(SQL Server/PostgreSQL × 8.3.27.2214/8.5.1.1529) are bound by index
SHA-256 `4a8e4d4c525b6e6daa4c2d5188a532fc052f2f98f8eaa45d60094f74422ebe76`.
The original paired SQL Server candidate was `e7416a697c894d479676d1cd259dd7081f004a57`.
Its actual native comparison showed the following differences, not just
differences in predicted DDL:

| Profile | Existing core clustered PK page-lock options | Generated clustered PK page-lock options | Core table escalation options |
|---|---:|---:|---:|
| 8.3.27.2214 | 14 | 215 | 10 |
| 8.5.1.1529 | 14 | 225 | 10 |

The pre-fix physical comparison classification SHA-256 is
`b8d0b1e641e2d425278be617971a30611217eacf6e35fdbfdb7259d5e8525d74`.

Six compact native empty/nonpredefined/predefined WebSocket controls on
both exact builds have no generated relations and **zero** transitions
of these core options. A retained WebSocket row and a logical Consts
name reservation are therefore insufficient to trigger the DDL policy.
A compact native enumeration control on each profile has two generated
relations, changes ten core escalation and fourteen retained page-lock
options, and creates two clustered primary keys with page locks disabled.
The 8.3.27 control uses a CF saved from the actual immutable native
applied reference; its older XML source alone does not create physical
relations on that exact SQL profile. The 8.5.1 control uses native XML
import. Reference indexes:

- Compact 27 negatives: `3ad16f40905de23ebbf4c7f3e517d08d8b698f7ad3b2a4cc997c57929d6cdcdb`.
- Compact 85 negatives: `29e6712b24c063b09c8fe695c17cbf28562bf260ff10702ce0580e3670b5e52e`.
- Compact enum 85 XML: `9505b37178266265b7153d02fba8da6dde31921ddc96ef25c3f68d719a15fe01`.
- Compact enum 27 CF: `1b817b128e9df3362ec4f7c3b87debc75f2a4846256825e8a5d710fc254d03fe`.

The schema-owned policy is activated only by a first publication that
creates physical relations. It binds actual system-assigned primary-key
names and expected ordered key columns instead of guessing generated
names. The former native trace DDL renderer remains unchanged; first
publication uses its measured clustered-PK lock options explicitly.
Publication records the exact preimage options, acquires the complete
core lockset, and seals the actual post-publication catalog proof under
the same transaction. Destructive recovery must match that postimage
before any write and restore the original option values, including a
pre-existing canonical value or `AUTO`, along with the staged records.

## Permanent regression and gates

The preliminary assertion at `dd6ac450a5ab9d9b6b52134e4a61c00a9d024422`
fails on missing DDL (red SHA-256
`1b7b5eff0b63f28b495e649ca7b09283fa7d6bdf01b134da826ea28e9c494c04`).
The compact negative references then refined the predicate: descriptor-only
publication must not apply the core transitions. The permanent tests
exercise the positive role inventory, absent/wrong primary-key refusal,
dynamic system names, exact inverse options, descriptor-only refusal of
a mismatched transition plan, and generated first-publication DDL.

Exact implementation `c666b2c29a487dd369f602ccac40b1fd04d340c5`, clean
embedded build identity; iter executable SHA-256
`c3ee9ee2cbf22c07cb00b32953f1509518c13596a3c505f5a30907f42b020a86`.

- `cargo test --locked -p ibcmd-config-apply --lib`: 289 passed, 13 ignored.
  Log SHA-256 `715becb90c3fe8c09cd64b470f0bfc8a00a3de74a0966837719c5ec7e30d05d8`.
- `cargo test --locked -p ibcmd-restructure-engine --lib restructure::tests_schema`:
  17 passed. Log SHA-256 `8bb6656055304763b247472bf3e0f93dcfb5248dea4e01380baa8093f5cba547`.
- Affected four-crate all-target Clippy with `-D warnings` passed.
  Log SHA-256 `54c956b42bccb898a39ecff00064c03333eea4cd895346e6d00b6438f051be81`.
- Physical adapter policy and its self-tests pass with no baseline change.

## Compact actual native-free CLI controls

Both exact versions perform the full create/import/apply/export/repeat
and executable recovery for a compact predefined WebSocket XML source.
No new physical relation or retained core lock option is introduced;
all recovered table rows, complete captured catalog and logical
fingerprints equal staging. Both owned SQL databases were dropped.
Receipt index SHA-256
`0a89ca446c68881ec820fd8de76552c0c9334c6b0477fbd879b0d988108b157b`.

The compact 27 CF enumeration completes the same CLI cycle on the new
first-publication policy. Its actual applied catalog matches the native
reference: 74 table definitions, 405 column definitions, 86 complete
index definitions/options; only nine independently assigned PK names
differ. After deliberately changing the retained `Config` primary key
page-lock option on that disposable database, its executable recovery
refuses with SQL error 57304 before mutation. All rows and complete
catalog remain exactly as they were after the intentional drift. The
database is then dropped. Receipt index SHA-256
`c14f801a8167794d6d016e1f91b99e1792ca969bd6aa880318d3c7b004a226b1`.

## Full current Coverage: applied catalog and recovery

The exact candidate runs actual CLI create/load CF/apply/export/repeat
and then executes the sealed SQL recovery script. Both database pairs
use the same frozen CF hash as their separately created native SQL
reference. All recorded step, snapshot and catalog hashes were checked.

| Profile / stage | Tables equal | Column definitions equal | Index definitions/options equal | Nonvolatile differences | Independently assigned PK name pairs |
|---|---:|---:|---:|---:|---:|
| 27, created/staged (each) | 72/72 | 401/401 | 82/82 | 0 | 7 |
| 27, applied | 413/413 | 2736/2736 | 1148/1148 | 0 | 222 |
| 85, created/staged (each) | 72/72 | 401/401 | 82/82 | 0 | 7 |
| 85, applied | 430/430 | 2854/2854 | 1195/1195 | 0 | 232 |

All remaining index-name differences are separately generated system PK
identities; their complete definitions and lock options match. Raw names
were retained separately and not claimed byte-identical. The full
catalog comparison aggregate SHA-256 is
`5fac5da38fae4facdac8e31ad049c9d44081b994689f8050a7196374d99e10b3`.

Both candidate repeat operations preserve the applied catalog; both
transaction-held recovery artifacts carry 17 typed core option preimages
and distinct exact pre/post catalog digests. Executing the recovery
script restores **all** physical table row contents (including service
timestamps/blob bytes and original row values), captured catalog
definitions and configuration/schema fingerprints to staging. Row
enumeration order alone is disregarded. Both owned disposable SQL
databases were dropped. The complete candidate receipt-index SHA-256 is
`ae93bd1b910c6e451ec837ba67e0a1212cded3254f3008544f79ad0be01fae49`.

This is exact measured first-publication catalog/option and recovery
evidence for the specified platforms, not a claim of globally identical
server-generated names or complete raw XML-import compiler parity.
