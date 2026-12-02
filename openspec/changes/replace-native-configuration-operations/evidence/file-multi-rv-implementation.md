# Native-free File multi-table record versions

This bounded #817 increment removes the obsolete cross-table RV refusal.
`migration::prepare` already enumerates physical live records separately for
each table and calls the shared `regenerated_row_version` encoder. Only the
unmeasured-batch guard was removed; the encoder, typed defaults, schema/index
checks, source fingerprint and atomic publisher remain unchanged.

Owned code/spec/tests commit: `3f6884df2c47b231f8918f8ed728241bc9fba315`.
The candidate includes reviewed parent `1409e0fc9e424f7ed64cadf302daf0e639c664e3`
through dependency-only merge `2e588b155f6118bcc2045c9624cfca53b5905abd`.
The parent already owns that foundation; the dependency merge is not an author
implementation commit to cherry-pick.

## Permanent evidence

The final generated positive test was run with the original guard restored:

```text
cargo test --locked -p ibcmd-config-apply populated_roots_start_independent_generated_version_sequences
```

It failed at the intended `File cross-table row-version assignment requires
measured native batch ordering` refusal. The test source and both production
source hashes are retained with `final-permanent-red.log`. Restoring the guard
removal passes. Tests use the public synthetic empty File fixture and generated
schemas/records; no native/private database or export tree was committed.

The new batch has three main records, two section records and one control
record. An interior free slot makes physical live traversal differ from primary
ID and the actual text index. Complete target rows check all copied values,
both independent RV sequences, an explicitly copied RV, false/zero/empty
defaults, zero7 Date, item-only NULL and section dates. Fields, index definitions,
index verification, initial records-object counters, exact backup and idle
repeat are checked together.

Separate tests prove that a corrupt second root index, a stale plan following
an independent write and a late publisher observer refusal/cancellation leave
the current file and recovery image unchanged. The observer cancellation is an
injected callback refusal; it is not a test of the process-global cancellation
flag. Existing cooperative table/row cancellation checks are unchanged.

Final checks on the dependency merge:

| Check | Result |
| --- | --- |
| Config-apply library | 260 passed, zero failed, six existing ignored |
| Narrow migration tests | 17 passed |
| Config-apply all-target clippy with `-D warnings` | passed |
| Physical-adapter policy | passed; no author baseline change |
| OpenSpec 1.6 strict | passed |

The dependency merge preserved every existing baseline file record and every
prior occurrence count; only the reviewed parent additions were included.
The parent's full CI is separate from this component's checks and review.

## Actual candidate CLI

```text
IBCMD_BUILD_COMMIT=2e588b155f6118bcc2045c9624cfca53b5905abd
IBCMD_BUILD_DIRTY=false
cargo build --locked --profile iter --bin ibcmd-rs --no-default-features
```

The copied candidate reports that exact commit and `dirty=false`. Its SHA256 is
`71fc29659410404636b53c4f659768997a10d8988b75b099ae3338138ebf1f4e`.
Each product command ran with PATH pointing to an empty directory. The build
excludes `platform-oracle`; the descendant watcher observed no native command.
Its final revision checks creation FILETIME to avoid attributing an unrelated
old process through a reused parent PID. Original harness traces are retained.

The [independently reviewed native matrix](file-rv-default-matrix.md) supplies
immutable references on 8.3.27.2214 and 8.5.1.1150. All candidate writes target
fresh copies. No new native invocation or cache was needed.

| Case | Source and strict preparation | Result |
| --- | --- | --- |
| 27 simultaneous two-root widening | exact retained source; own XML import | apply/export/repeat passed |
| 85 simultaneous two-root widening | genuine active File→own CF save/export; only two length spans edited; strict CF load | load/apply/export/repeat passed |
| 85 deleted-slot reuse then two-root widening | same strict CF route; only the two length spans edited | load/apply/export/repeat passed |
| 85 populated Date/Boolean/item-only/section additions | exact four canonical raw child blocks inserted, all other owner bytes and files retained; strict CF load | load/apply/export/repeat passed |

For the addition case, removing only the four new canonical child blocks
reproduces the complete original owner XML bytes. Their identities/properties
come from own export of the genuine saved NativeAdd state. No XML reserializer,
verification bypass or production normalization is used. BOM and the existing
bytes/line endings are preserved.

Across four cases, all 12 application-table postimages match the native reference
in every field/index definition, all 24 complete raw and typed records and
physical positions, all 96 ordered index keys/record numbers and all 24 bytes
of every data-object header. Allocation page addresses are retained separately.
The new 85 dates are physical zero7, the item-only Date is NULL on the folder and
Boolean defaults are false. Import/load staging preserves every application
fact. Each backup equals the complete staged preimage. Four restored backups
successfully reapply to exactly the same complete application facts. Every
idle repeat leaves the whole database and backup bytes unchanged.

Raw index-object bytes are **not** identical. In the widened roots, control/main native object
counters are 11/4 and 17/6 versus own 1/1; allocation and internal storage bytes
also differ. Every changed byte range and both raw headers are retained.
This is the existing [File consumer index-representation limitation](../../../../docs/apply/evidence/file-structural-consumer.md),
not a claim of raw index-object or whole-database byte parity.

## Preserved refusals and receipts

Three direct 85 imports of the transformed 27 input XML were refused before
writing because they did not reproduce the exact edited representation.
That source was accepted as input by native 85; it was not native 85's canonical
export. An initial hand-composed addition also had different empty-tag spacing
and indentation. Offline comparison found all four attribute identities and
properties identical to the genuine NativeAdd state. A fresh canonical-block
fixture then passed the original strict checks and the actual cycle above.
All failures and unchanged input hashes are retained; no guard was weakened.

The immutable laboratory manifest is
`file-rv-oracles/matrix-62b591b46b/file-multi-rv-implementation-manifest.json`,
SHA256 `1d1a70f06077b4de49a2a6d3951d378788fa3933ca7264272719c9b119ce9ca3`.
It seals binary/source/harness hashes, command/process traces, input and output
snapshots, native postimages, exact index byte deltas, recovery images and gates.
The postimage comparison SHA256 is
`45a1b892de286c84ad8f8686a76bdb72fa81515718d9ead07f1cc58436eb5612`.

Independent implementation review approved the component after repeating all
four fresh cycles, 260 unit tests, clippy, policy, format and strict OpenSpec.
Exact copies of the author's staged databases produced identical export trees.
Fresh reimports produced different catalog configVersion values in
ConfigDumpInfo.xml; their complete differences are retained, and all 36 exported
versions match the actual staged/live version maps. ConfigDumpInfo.xml was
neither removed from comparison nor normalized to claim native byte parity.
The review report SHA256 is
`dbd24eca949737072fc1606896c3b3d9ebcd482784017baf8a4edb5ca0a330dc`.

After integration with the current master and reviewed CAS changes, all 17 File
migration tests and root all-target compilation passed. Final integrated CI
remains a merge gate.
This does not complete #817, every metadata family, arbitrary File formats,
extension/predefined transitions or raw internal index-byte parity.
