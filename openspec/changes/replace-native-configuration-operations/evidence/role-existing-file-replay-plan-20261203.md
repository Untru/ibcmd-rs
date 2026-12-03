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
