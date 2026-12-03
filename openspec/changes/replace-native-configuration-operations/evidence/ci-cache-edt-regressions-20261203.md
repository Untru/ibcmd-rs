# Independent diagnosis of cache-slot and typed EDT CI regressions — 2026-12-03

Refs #817. The integrated root gate at `1fa875157093dde98f28ede2fa02585601dcf57f`
failed two existing tests. Both original tests independently passed when run
on the exact merge base `7aa4d29a9c4db259df1ec2a5a9436e645e258399`:

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features cache_slot_inspection::actual_exchange_plan_retains_conditional_not_stored_and_present_tail -- --exact
  1 passed, 0 failed
cargo test --locked -p ibcmd-rs --test integration --no-default-features direct_edt_import::native_1150_edt_pictures_import_with_verification_and_reject_1529_atomically -- --exact
  1 passed, 0 failed
```

## ExchangePlan inspection

The integrated failure was a difference of one entry between the map built
from shared present inspection facts and `RecordMap::new`: the latter had
`ThisNode` at its canonical position and the former did not. Commit
`4226a38d7e746f3471d91e2e2d9151634d401811` added the `ThisNode` name to the
map to implement verified exchange-plan first publication. The existing
schema declaration already supplied `Slot::ThisNode`, and the inspector
already exposed the role and borrowed range. It was not a changed raw layout
or a missing native value; the public role's `name()` omitted the spelling.

Expose that same name through the shared role, rather than maintaining a
special case in the map. No record offsets, layout gates, record decoding or
publication rules change. The existing exact full map, borrowed slices,
generated pairs and conditional tail assertions remain. The regression also
requires the `ThisNode` role to remain present and expose the declared identity
on both recorded layout branches. The native current-node lifecycle evidence
remains in `initial-exchange-plans-20261203.md`.

## Typed EDT and historical empty appearance Picture values

The old test required an atomic refusal when a historical 1150 stored-empty
Picture was imported into 1529, before actual same-source native import
measurements established that this specific source spelling is accepted and
canonicalized. The correction to the XML import verifier in `da8167242`
implements that measured behavior. The old negative assertion then failed.

The independent compact native 1529 English-script control from
`dcs-parameter-storage-canonicalization-20261203.md` provides an exact
same-input oracle for this test. Its aggregate SHA-256 is
`d7dd09efb487b1b338c23523c4c06b647f8b7b567ea1b65c71f0cbb51f6ad71e`, and the
specific English/English-locale control manifest SHA-256 is
`2fafd16b8263c3fa362d1f12f69a697d533a9ee4e4b6fd99b8bb921b8f556db1`.

| Complete `CovCompositionStandardPictures/Ext/Template.xml` | SHA-256 |
| --- | --- |
| Pinned native 1150 donor, identical to the actual oracle input | `975d12cce9fcfdfc89f0e7c0e1d7eacdfb1dc4c3d3e0240511b8bf8e086376dc` |
| Actual native 1529 export, identical to the pinned native 1529 combined file | `6c6448996f20a1e31376be33754c627a3bab66e760bb392a6162c16843e568b9` |

Both fixture trees are from pin `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`.
The other 16 complete template bodies in the compact donor match the current
native combined fixture at their respective paths. The 17-body comparison
therefore checks both the changed body and the unchanged bodies. No expected
XML is produced by the candidate, no vendor files or baselines are changed.

The merge-base CLI, with the provenance removed from the converted donor and
empty PATH, additionally reproduced the actual historical false refusal using
`infobase create --create-database --platform=8.5.1.1529` followed by
`infobase config import --source-format=edt
--source-profile=edt-2025.2.3-xml-2.21 --platform=8.5.1.1529 --verify`.
It reported exactly one differing file of 37 (the three historical empty
Picture values), exit -1 and unchanged database bytes. The existing sealed
candidate from the DCS import proof (`3ed194a155c0023521b3737b110ea0b7551e9e4c`)
accepted that same typed input, and a subsequent exact-build export matched
all 17 current native template bodies. Adding an unmodeled attribute to the
typed empty Picture still refused without changing database bytes.

The corrected integration contract tests all 17 native body bytes for both
1150 routes (flag and settings) and the 1529 target in a separate disposable
infobase, checks verification reports, proves source project stability and
retains an atomic refusal of an intentionally unmodeled Picture attribute.
This is a focused correction to an old expectation after independent actual
native proof, not a relaxation of the verification policy or full #817
acceptance.

## Final focused verification

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features -- cache_slot_inspection:: direct_edt_import:: --test-threads=2
  12 passed, 0 failed, 0 ignored (8 cache-slot and 4 direct-EDT tests)
pwsh -NoProfile -File tools/validate-physical-adapter-policy.ps1
  passed without baseline changes
```

The corrected test requires three complete native body comparisons (17/17
each for explicit 1150, settings-bound 1150 and explicit 1529). Its final
negative case uses the exact original line endings and an intentionally
unknown `unexpected` attribute on one Picture value. The actual integrated
verification diagnostic is `picture value has unmodeled attributes` and names
the affected template; the target `1Cv8.1CD` and typed source project are
unchanged. The full integrated gate is separately required for #817.
