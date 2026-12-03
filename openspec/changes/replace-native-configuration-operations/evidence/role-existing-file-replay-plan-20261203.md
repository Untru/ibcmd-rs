# Compact existing File Role replay, revision 2

`tools/replay-existing-role-rights.py` is a new companion to the immutable
original failing replay (script SHA-256
`88ab7283009973934df695c2060aa0be75632d5e34c1dc5fe122bda212199c0d`,
red manifest `15f8423ba88c53ebef0d1a2902e12b99a086307c68bc3468da5e27b59c7458f2`).
It does not change the historical script or evidence. The two independently
native-created Role configurations provide exact raw Rights and cache/schema
facts; they remain **first-application** controls, not native existing-state
postimages. The expected canonical Rights.xml is the known own read-only
export of each exact independently native-created NEW donor, not a direct
native XML export ([source intake evidence](existing-role-source-intake-20261203.md)).

The default command is a read-only preflight. Supply the existing lab root,
sealed typed Role receipt helper, and the two immutable canonical XML
witnesses. Use `--execute` only after a freshly sealed own product commit
is available and the preflight reserves enough space for the selected profiles
(both by default):

```powershell
python -B tools/replay-existing-role-rights.py `
  --lab-root $lab `
  --role-receipt $sealedRoleReceipt `
  --role-receipt-sha256 20e201937c7852b21225e3b5c6b471b93dc1381eba07c8738f723a375872241b `
  --canonical27 $canonicalRights27 `
  --canonical85 $canonicalRights85

# To run after space recovery (same arguments, plus):
# --binary $sealedProduct --commit $fullCommit --binary-sha256 $productSha --execute
# To run one exact profile while retaining the same reserve, add:
# --profile 8.3.27.2214
```

This requires the existing frozen donor manifests, reader and original RED
receipt in the selected laboratory. The reader, native source and raw
snapshot hashes are checked, as are the known canonical XML hashes and
the exact typed helper executable. No platform executable or fallback PATH
is available in any candidate command. Each profile has a fresh owned
disposable database cloned from the old donor, its own working data directory
and immutable command/snapshot receipts.

The acceptance retains the original complete stage-promotion, native raw
Rights, 17 logical service payloads, exact schema, unrelated physical table
and Config payload, licence-row and repeat-no-write assertions. A changed
staged Rights body must already match the pinned native new plaintext. The
unrelated Params/Files rows, preserved SI payloads and renewed version epoch
are individually checked. All source/output paths other than the one edited
Rights.xml remain byte-equal, except the intentional ConfigDumpInfo generation
record. The edited source is compared by the exact typed Role projection;
the exported Rights.xml must then match the pinned canonical XML SHA-256,
and the original generated source is never overwritten with canonical output.
Donor databases, snapshots, source trees and canonical witness hashes are
checked unchanged after every case, including refusals.

## Read-only preflight result

The exact two-profile preflight succeeded in binding all witnesses and in
the typed source-to-canonical comparison, but the then-current free space
did not permit execution. The conservative planning allowance is not a
measured maximum. It includes retained base/backups/snapshots/source/logs
for both profiles and a separate serial temporary peak margin.

| Value | Bytes |
| --- | ---: |
| Donor File database, each | 3,899,392 |
| Largest retained donor row snapshot | 419,149 |
| Largest generated source tree | 66,086 |
| Combined retained allowance | 61,579,760 |
| Serial temporary peak allowance | 32,374,784 |
| Combined estimated peak | 93,954,544 |
| Free at dry-run | 16,178,671,616 |
| Mandatory F reserve | 16,106,127,360 |
| Margin after estimate | -21,410,288 |

Dry-run log SHA-256
`DBB6D2DA88E2D12A6002740DFCDEDD93B669941FE23374269DF0C10930EC5491`.
The actual run refuses before creating any directory if the selected
estimate would cross the 15 GiB reserve, and rechecks remaining reserve
before each command. No native process, candidate infobase mutation or F
laboratory output was created by this preflight. Actual integrated CLI
acceptance remains a subsequent measurement.

## Profile selection preflight

The optional repeatable `--profile` flag allows the two exact profiles to
be measured in independent immutable runs without lowering the reserve or
changing any of the per-profile assertions. Duplicate selections are refused;
the default is still the full two-profile matrix. The receipt explicitly
records both `selected_profiles` and `all_required_profiles` so one completed
profile is not reported as matrix acceptance. A read-only preflight on
2026-12-03 with `--profile 8.3.27.2214` measured:

| Value | Bytes |
| --- | ---: |
| Free at dry-run | 16,178,667,520 |
| Mandatory F reserve | 16,106,127,360 |
| Selected retained allowance | 30,783,610 |
| Serial temporary peak allowance | 32,374,784 |
| Selected estimated peak | 63,158,394 |
| Margin after selected estimate | 9,381,766 |
| Margin with default two profiles | -21,414,384 |

The selected run was eligible at that instant, not executed. Check the
current free space and re-run preflight with the sealed candidate before
execution; measure the other profile separately or run both when eligible.

## Actual own File replay — 8.3.27.2214

The exact sealed candidate `a2c42bd410c496ccb47fe6fdaa5464f0979be95f`
(dirty=false, SHA-256
`574f5a3ca27d009975b80bb72e5ff3628c80f26bc57decede2443d3e4b9edd2e`)
passed the selected 8.3.27.2214 run. Local immutable manifest:
`existing-role-rights-file-v2-a2c42bd41-de08d88e/manifest.json`, SHA-256
`c7725863e3037e424edbbb4b71120854ec657a146a7d0e629257e67baba76613`.
Replay script SHA-256
`e9e8d6df2ae477bb258ae64d09f1268d5e4650d44fc09b39f87bb4722259d8da`.
All nine own snapshot/export/import/apply/readback/repeat commands exited 0.
The retained receipt records `all_required_profiles=false` and
`strict_pass=true` for the single case.

| Invariant | Result |
| --- | --- |
| Native raw Rights plaintext (new donor) | exact `da58a059b0f3c53e4e2115c527b2c85c512b1d5c7014d11121b0552eedb8d60c` |
| Canonical own export of native new donor | exact `cb13fb61e056bb03b95623c7a8d4ad06bd1d8a6e90e435e3813772da1a8ca652` |
| Typed source-to-canonical receipt | all XML/plaintext/canonical hashes matched |
| All staged Config parts and headers promoted | exact; ConfigSave empty |
| DBSchema + SI/DBNames payloads | exact DBSchema, 17/17 SI/DBNames |
| Unrelated Config payloads, Params/Files, nonservice data and license rows | unchanged |
| Ordinary service epoch | 16 fresh SI IDs; fresh mobile head, prior history retained |
| Complete output source inventory | 47 files; no missing/extra; only intended Rights differs from authored edit before canonicalization (excluding derived generation info) |
| Repeat apply including stored data | byte-identical |
| Frozen donor and edited-source integrity | passed |

Only the independently native-created first-apply donors provide the raw
oracle. Native **existing** membership/security transitions and same-stage
comparison and live SQL remain open. At the time of the 27 run, the exact
8.5.1.1529 donor replay was still pending. After the
27 run, read-only 85 preflight had 16,168,935,424 free bytes against the
unchanged 16,106,127,360 reserve plus 63,170,934 selected estimated peak.
It correctly refused eligibility by 362,870 bytes. No second case was
started and no native executable was used by this candidate replay.

## Actual own File replay — 8.5.1.1529 (2026-12-04)

The earlier retained allowance budgeted five complete 1CD copies, but the
completed 27 run retains exactly a working 1CD and its replaced-in-place
backup; the before/staged/applied readbacks are JSON, not additional 1CDs.
Its complete retained tree is 9,364,201 bytes. The same runner now budgets
three retained complete database images (one additional margin), six row
snapshots, six source trees and 8 MiB logs; the four temporary database
images and 16 MiB scratch allowance and actual 15 GiB free-space reserve
are unchanged. The guard rechecks actual space before every command. This
is an execution estimate, not a product size limit or measured peak.

The 85 preflight was eligible: 16,168,914,944 free bytes, mandatory reserve
16,106,127,360, estimated retained 22,997,366, temporary 32,374,784,
total 55,372,150, margin 7,415,434. The same sealed `a2c42bd410c496ccb47fe6fdaa5464f0979be95f`
candidate and SHA-256 as the 27 run executed all nine commands with exit 0;
the selected receipt is complete with `strict_pass=true`. Manifest
`existing-role-rights-file-v2-a2c42bd41-e817e649/manifest.json`, SHA-256
`ff3ee71ed31c5d41e488d7ffde44866f21a312dc610d2ef567f35fb03a1244fa`.
Updated replay script SHA-256
`0ba1f8ce64c98902905d47794d0df47e506881d315b88451a1302bd79be089ed`.

| Invariant | Result |
| --- | --- |
| Native raw Rights plaintext (new donor) | exact `6dad8c081f5fc598a4a1f71a2f6d3deaae55a7d4e83296fdf0410b2660a80bfb` |
| Canonical own export of native new donor | exact `216f9bf6e9b239300c603913bfd5618b45f509bd65222c85646f386f530827af` |
| All staged parts and headers promoted, stage emptied | exact |
| DBSchema and SI/DBNames | exact, 17/17 |
| Unrelated Config payloads, Params/Files, physical nonservice data and license | unchanged |
| Ordinary epoch and typed source receipt | exact |
| Complete output source inventory | 47 files; no missing/extra; only the intended Rights canonical projection differs from the authored edit (excluding derived generation info) |
| Repeat and donor/source integrity | exact |

Actual retained result is 9,400,822 bytes; free space after the run is
16,159,178,752 bytes, still above reserve. These two independent successful
single-profile receipts together cover the specified File donor pair on the
same binary. They do not replace native same-stage Role security or SQL
execution, nor certify a later candidate build.
