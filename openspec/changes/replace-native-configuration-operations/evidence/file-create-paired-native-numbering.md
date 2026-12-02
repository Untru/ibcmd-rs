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
The complete fresh File lifecycle requires a new sealed candidate run.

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
