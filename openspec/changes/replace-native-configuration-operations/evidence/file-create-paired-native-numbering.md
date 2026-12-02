# File create: paired native system schema and names

The complete Windows native File creation reference now includes both
8.3.27.2214 and 8.5.1.1529, and `ru_RU`, `en_US`, and `en_US_POSIX` on each.
All six independent empty databases have the same 49-table DBSchema and
52-entry global DBNames as the existing measured Windows SQL creation
artifacts. DBSchema is 22,114 bytes, SHA-256
`14c15a71135ffcd7e4b28190d9e468680c259a5d2706b5b728242ecd91617672`.

The bundled older Linux native locale seeds have a different native order
(for example `STTSettings` is allocation 1, rather than 45). Their original
DBSchema and DBNames are a coherent pair. The former own File creator
replaced their DBNames with the Windows SQL map but retained the old
DBSchema and SchemaStorage. The fresh XML first-apply test exposed this
before and after application: all 49 system entries differed only in their
assigned number/order, while all four newly generated application entries
were identical. All compared physical table shapes were equal. A native
saved-stage first application was exact in schema, names and generated
records, distinguishing the creator defect from the first-apply planner.
Immutable comparison report SHA-256 values:

- Before apply: `acc74454d307d50e6fe587634a5f1c431be5024fb1d2016d95869c8dbb0a7ae6`.
- After apply: `40b6d881bd610c22ffd32226651e68f55117bf5c749d289cc10517ad0ae3eb76`.

File create now validates the complete global name/schema binding on its
empty seed, verifies the unmodified table definitions (all fields except
the assigned number) and the physical inventory before selecting the
measured Windows creation pair, and writes Params, Files and both schema
images in one existing verified File mutation. On other hosts it retains
the bundled seed's coherent original native names/schema pair rather than
mixing it with a different platform map. The existing independent locale
seed, unique instance parameters and publication/backup checks remain.
This is not a new runtime dependency or a claim of fresh Linux native
parity for an unmeasured profile.

The permanent test failed on 27/POSIX (`STTSettings` 45 vs 1), RED log
`e3b164e1e622fe03e4f8f1ad7a07a2dc28952196691e54a6f452a79bdee03213`.
Final `infobase_create::tests::` passed all six tests, including the new
full three-locale/two-profile paired binding, schema-storage matching and
Windows exact-byte checks: log
`a2a630250ceef0111d1606d0239e3eea3230219809d99f132e272490fc3104cc`.
Affected schema crate Clippy and physical-adapter policy passed; Clippy log
`9b63a50115df8125429b90f698bce22c972ac196b5f8529fe8a2a6c77afedce2`.
## Independent observed File publication checkpoint

The paired-creator change `635f317883f6cfab0eda1adb46a5579c32ba2fe6` passed
independent review (report SHA-256
`62490f8a5d11bc6692c6e8e3d94a415d5d065481251b118d0a49b13bc0c56e4b`).
The clean default-feature-disabled candidate's SHA-256 was
`f9ef37235f8b2ec871f39b38e6fa7c431d90355cd9f3d9a843aad35782b29298`.
Its two clean-room enum cohorts, both 8.3.27.2214 and 8.5.1.1529, completed
all three routes: existing staged copy, own create/import XML, and own
create/load CF. All twelve publication and restored-backup reapplication
cases match full DBSchema, DBNames, sixteen inflated SI rows and physical enum
tables with the three generated rows. Every idle repeat leaves the entire
database and backup byte-identical. The observer saw no native tool
descendant and no observation error under the empty candidate PATH.

Complete manifest SHA-256
`154ef9e19567bd4599ba8112a7b339cc2ab70996cca2ea65e5bfb4596c09d743`;
process observer `1a419b1c6856c9e32b035a8b133836a933443e40b7c288509a6e0482f8896e1c`.
The export comparison retains ConfigDumpInfo.xml. On all four fresh XML
imports only its independently generated `configVersion` fields differ;
all 66 actual exported tokens were checked against both the backup's
CONFIGSAVE and current CONFIG version maps (read-only report SHA-256
`d3d4c118cadebd4feff4158a0ffd53e21a844c598904ae4df8bdc9206f6bbc71`).
Saved-stage and fresh-CF enum-only exports are wholly byte-identical; the
mixed cohort still has three managed-form XML differences in those two
routes pending the separate form correction. No missing or extra files
occurred. This is an enumeration checkpoint, not completed full File parity.

## Independent real SQL seeded-publication checkpoint

On integrated candidate `c93eb3d0372f605347235da8bb84ea6c910dc13a` the local
affected gate passed 29/29 steps and a fresh default-feature-disabled
binary was sealed, SHA-256
`424f544db9c68f2e3cb07c3d55380a2810626a83a4df54b1275f062875c4731c`.
Its compile-time commit and clean flag were independently read back.

Four real disposable SQL bases were then created and staged by this own
binary using public clean-room enumeration XML, with no native tool in
the candidate environment. The matching compiled live test harnesses
performed typed first publication, rehearsal, repeat, exact generated
record validation and recovery. PostgreSQL 8.3.27/8.5.1.1529 and MSSQL
8.3.27/8.5.1.1150 all passed. All four disposable databases were verified
absent after scoped cleanup. The process lifetime observer saw no forbidden
platform descendant or observation error during this bounded run. This
observation supplements—not replaces—the empty PATH/discovery boundary.

Immutable bounded acceptance manifest
`a81e07b593920e3b100a7d1c52800221f7ff409e0d290f235ab8428b7bab3d7f`;
observer report
`ae27c07f3d82c9608289052ab10364509817ce3aa157ac9421c3dd6f3aab0fdb`.
This is a complete initial enumeration seed recovery checkpoint, not a
claim of all metadata families, all modes or full #817 acceptance.
