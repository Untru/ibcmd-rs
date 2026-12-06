# Archive-to-database versions conversion — #817

The ordinary database version readers remain strict. A native readback of
an inconsistent **database** count can truncate `ConfigDumpInfo.xml` even
when native export returns zero, as recorded in
[versions count readback](versions-count-native-readback.md). The archive
envelope and native `config load` are a separate boundary.

## Frozen archive and staged inventory

Public synthetic Coverage references at `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`
and the earlier combined fixture were read independently on both platform
builds and both database locales. Counts include the empty-named generation
pair. The native stage inventory exactly matches the physical archive's
names; every non-`versions` packed row is byte-identical.

| Fixture/profile (both locales) | Physical rows | Archived declared / actual pairs | Native staged pairs |
|---|---:|---:|---:|
| Current 8.3.27.2214 | 2614 | 2610 / 2612 | 2615 |
| Current 8.5.1.1529 | 4382 | 4378 / 4380 | 4383 |
| Earlier 8.3.27.2214 | 2502 | 2498 / 2500 | 2503 |
| Earlier 8.5.1.1529 | 4268 | 4266 / 4266 | 4269 |

Each archive lists every ordinary non-service row, and omits embedded
`root`, `version`, `versions`. The staged generation and every pair within
the declared count equal the archive. For each two-pair deficit, the two
remaining serialized archive rows have zero version identities in the
database, while their stored payloads are still exact. Native sets omitted
root/version to zero and produces a fresh `versions` identity. The complete
eight-case audit receipt `cf-versions-archive-readback-receipt-20261203.json`
has SHA-256
`2518a0022c621ffc8ec58bfc7f19dbfa3b1bff5f3144c2d62de65ff2fcf65500`.

## Exact-count and already-expanded controls

Fresh native loads into unique empty disposable databases confirm the same
ordinary version expansion independently of archive size or backend. The
four exact-count unexpanded inputs were `tiny.cf`, both profile's generated
25-pair synthetic Help controls, and the earlier 8.5 Coverage. All File and
PostgreSQL routes succeeded; 5→8, 25→28, and 4266→4269 pairs respectively.
The SQL control cluster identity was checked before both creation and
cleanup. The two-profile compact `help25` runs and the current tiny
control refute the earlier comment claiming all tiny archive bytes were
unchanged in PostgreSQL.

The existing own base-free compiler also generated a tiny archive with all
three service entries listed. Native load on each of File/PostgreSQL/MSSQL
preserves its counted non-service **and root/version** identities, replacing
only the `versions` identity; 8→8 pairs. The unexpanded tiny MSSQL native
load also expands 5→8. Across all twelve fresh cases every other packed
payload and complete physical inventory is equal. All newly created SQL
databases were dropped. Full Coverage keeps the previous frozen input;
no typical application base is used.

Readback manifests include exact program/CF hashes, commands, raw snapshot
hashes and every comparison. Ordinary complete unexpanded controls aggregate
`native-cf-versions-envelope-controls-97fe071f/aggregate.json` SHA-256
`361aa5291a657487849635be5528d37a472564821ef1a21f90a2c0c619503b45`;
expanded/MSSQL aggregate
`native-cf-expanded-envelope-controls-0e31c09b/aggregate.json` SHA-256
`9a2ef177d72e4e80f2000c1bfbff26207eec69ade6658c1a142b8f32db9fb174`.

## Help body with zero staged version

Two separate clean-room controls copied the native synthetic 25-pair Help
CF and changed only the `versions` counter to 23. The packed archive
inventory and every non-versions digest stayed equal. Both native File
loads produced a complete 28-pair map and assigned the uncounted trailing
Help asset version zero. Native apply succeeded; each of three language
document indexes contained exactly nine rather than ten documents. Only
the zero-version help asset's URL was absent. The stored Help body remains
in Config. The native HelpSearch writer must therefore exclude such an
asset from index publication rather than write a zero fingerprint. The
omitted 27 document was original ID 1, and the omitted 85 document was
original ID 5. Surviving documents retain their relative order and are
renumbered contiguously 1–9. This is
independent of the versions conversion and does not validate morphology.
Aggregate `native-cf-nil-help-tail-51f9f06a/aggregate.json` SHA-256
`6071f2ae1891b0d8867ec562dab827cc220508679954d64e78ce512b3a1ca3f7`.

## Failing-first and verification

- `0640d422b521c3d265d62922f13fbf3165142e2e` added the actual shared CF
  load route control. RED: `configuration versions pair count differs from
  its payload`. The correction preserves every non-versions packed row,
  validates the complete staged inventory and retains strict ordinary
  count refusal for the original archived row.
- `5e40517ef966604b987b15c7cb92de40e8fcca6b` added the exact-count archive
  assertion. RED: `native load must expand the complete archive`.
- `cargo test --locked -p ibcmd-restructure --lib configuration_service::`
  passes seven tests, including exact-count/expanded controls, strict count,
  trailing order, malformed UUID, duplicate name, case-collision and
  unmatched incomplete inventory rejection; affected crate Clippy passes.
- On the first correction, the root `mssql::cf_load_stage::tests::` suite
  passed four tests, `postgres_infobase::tests::` passed four; the ordinary
  `ibcmd-config-apply` versions suite preserved all four passing tests.
  Complete correctly counted inventories receive the same shared conversion;
  correctly counted unclassified inventories retain their existing apply
  validation. The script-only archive extraction keeps its original bytes.

The actual full candidate native-free lifecycle is measured separately;
native readback and portable parser tests alone do not complete #817.
