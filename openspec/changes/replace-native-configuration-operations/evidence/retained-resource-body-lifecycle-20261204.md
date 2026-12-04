# Combined retained resource lifecycle and exact source omission (#817)

The new own-only runner `tools/own-retained-resources-sql.py` uses the
independent frozen 55-file root-resource control
`initial-templates-extended-64befd67c9/manifest.json` (SHA256
`764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1`)
and the public `1c-fixtures` pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
Every SQL seed is created by the candidate from canonical own source.
The File lane uses its own new database, a counts-only independent
nonservice table/index comparator, and the same authored states. It
does not export user-security data. All source, CF and database operations
use the candidate, with empty PATH and platform discovery removed.

The root cohort covers 22 resource identities across Style, CommonPicture,
CommonTemplate and CommonModule, including text/binary, graphical schema,
DCS and spreadsheet bodies, compound pictures and text modules. Nine
states cover body and descriptor edits, their reversals, body-only omission
and restoration, complete membership removal, bare descriptor addition
and restoration of bodies. The other cohort covers the eleven supported
reference-owner Template families simultaneously (Catalog, Document,
Report, DataProcessor, Enum, ExchangePlan, three charts, BusinessProcess
and Task), including TextDocument and BinaryData bodies. Its nine states
include add/edit/omit/restore/remove/readd and exact inverse. Incomplete
picture and wrongly typed Template asset imports must refuse without a
change to the prepared or active database. SQL states additionally compare
the exact active resource census, ordered unrelated Registry
records, selected owner/class/name records, DBNames and inverse SI caches.
All states require exact source readback and canonical ConfigDumpInfo names
and an unchanged repeat. Native generation bytes are not equated between
independent new databases.

## Failing-first actual SQL run

Clean sealed `bdb4a2537389546f61e0d873df4331777ddd708d`
(SHA256 `295b6aeab5a5b64c156d538f0e268a313eb56886b0accc55b684fc3100b93f35`):
both mixed MSSQL 8.3.27 cycles passed their first four states and refused
the fifth, `omit-bodies-import`. The root case attempted to read the
already omitted `GraphicalSchema Template .../Ext/Template.xml`; the owned
case reported **11** old `Template.txt`/`Template.bin` files that would
remain in the target and explicitly refused before writing ConfigSave.
No `--no-verify`, native source operation or base-free overwrite was used.
Failure receipt `own-retained-resources-sql-84e5a94012e84591badfce46ea8c8bac/manifest.json`,
SHA256 `637aec9bdcb12cd1e85e8ee8231be3cf9662b1a726f6a30eebbd32fb5bbf083d`.
Both disposable databases were dropped and their absence verified.

The same pre-fix binary passed both positive PostgreSQL cohorts on both
profiles: 36/36 directed states in four real databases. The immutable
manifests are `own-retained-resources-sql-a3428b7d181b41568f2fa94328aba8fe`,
SHA256 `7974cfaca4b0dd1df0036b6fb5b1e2f145ba4c694cf38a847740716a7b923009`,
and `own-retained-resources-sql-dcd06a7a0c444a9d960d3e972caecc67`,
SHA256 `1307700f920d590166e1cddff3c0cd56ab7c7a03e61afccdfd7c021bcea23cc2`.
All four databases were dropped; both root and owned scopes are positive
on both exact profiles. These runs preceded the two malformed-source
controls. Four File cases on both profiles also passed 36/36 directed
states plus all four unchanged-image refusals with the same binary and
counts-only comparator `4a681297628bd66a1783d16a17be2ed36d72aeca7cace91678ea5079cd27cfed`.
The File manifest is
`own-retained-resources-sql-8ca73230a8954ba7bec893a7ddfd29f8`,
SHA256 `604790b3a027cb43c166e2c9ab170dc6ff051d145c4ab520b9b32fd6286daf52`.
Each File scratch tree was removed before the next case.

## Shared MSSQL source correction

The whole-source stage now has one typed optional-resource body omission
proof, reusing the existing exact prior exported descriptor capture and
manifest-bound source reader. A root resource binds the same retained
descriptor; an owned Template must additionally bind the same declaring
owner and uniquely declared member. Template types must match, and the
prior main source asset must actually be missing. Alternate body files or
remaining compound assets do not authorize removal. The resulting typed
body name is selected from the existing storage suffix, not inferred from
an arbitrary file path. The versions census refuses duplicate, conflicting
or absent descriptor/owner/body entries, and the stage rejects simultaneous
body staging and removal. GraphicalSchema preparation does not fetch or
read a body that is absent in the source. The original strict complete
candidate readback remains mandatory.

The six `mssql::stage_guard::tests::retained_` tests passed, including the
new root resource and owned-template cases with stale UUID, owner, wrong
type and residual asset refusals.

## Second sealed matrix: omission and independent remaining defects

Commit `9a589e2557121cc75e9fd33ccf239a562d4e8272`, executable SHA256
`981f5661360e5b752965b8010f37a5a9c0953f2fd22aeab1f726b92faf6e4aa9`:

| Backend | 8.3.27 root/owned | 8.5.1 root/owned | Manifest SHA256 |
| --- | --- | --- | --- |
| File | pass/pass | pass/pass | `9b5a4a3f9cecd7ab0f72eb7d8a338232c577251d6e5b0fd520d1d55003aa3c9d` |
| PostgreSQL | pass/pass | pass/pass | `3e617fe6ebb632b7526113831454ef8a60dafcc87e45fded3e99a99abf109828` |
| MSSQL | safe refusal/pass | safe refusal/pass | `97ece4171555ff2fa99bc72817e94b2793dbaacc3da9d1a9bb603eaf1463d287` |

Root and owned positive cohorts on File and PostgreSQL completed all
36 directed states per backend; MSSQL owned Templates completed all 18
directed states across the two profiles. MSSQL 8.3.27 root omission now
passes import, apply, export and no-op repeat; the subsequent restoration
refused because the SpreadsheetDocument writer required a nonexistent
prior Config body. MSSQL 8.5.1 root first body-only replacement refused
before publication: the ordinary Help stage reported an unmeasured
versioned root resource row. Both refusals verified the unchanged image.
Manifests are respectively `own-retained-resources-sql-8688d56f39b24fca86354297c816a1b6`,
`own-retained-resources-sql-6b4df95a448d41cc9902b38552213b4e`, and
`own-retained-resources-sql-5ea2a4410fff4cdfbc6a81492ba7af9e`.
Each recorded zero native invocations. All eight SQL candidates were
dropped and their absence verified, with scratch cleanup completed;
File disposable trees were also cleaned. Broader #817 acceptance remains open.

## Restoration and retained-body publication correction

The optional previous physical row reader now distinguishes an actual
absent row from a read/transport/decoding error by its typed error.
SpreadsheetDocument restoration reuses the typed compiler result when
there is no previous body; it preserves the preceding language spelling
when there is one. GraphicalSchema likewise no longer conflates failed
retrieval and absence.

The shared retained CommonForm body-only gate now covers the isolated
cohort of Style, CommonTemplate, CommonPicture, CommonModule and
CommonForm. The exact root owner/body routing, closed version census,
typed codec and complete unchanged registry preimage remain required.
CommonForm caches, when applicable, are checked and kept unchanged. The
nonstructural path does not impose unrelated extension removal. The
existing typed Style/CommonTemplate copy validator is composed with the
root projection, not skipped. Mixed edits continue through their own
admission route.

Verification (base `9a589e2557121cc75e9fd33ccf239a562d4e8272`):

- `cargo test --locked -p ibcmd-rs --lib optional_config_blob_distinguishes_absence_from_read_failure --no-default-features`: 1 passed.
- `cargo test --locked -p ibcmd-rs --lib prepares_base_free_spreadsheet_template_without_fetching_base_blob --no-default-features`: 1 passed.
- `cargo xtask check --base 9a589e2557121cc75e9fd33ccf239a562d4e8272`: 4/4 steps, including 477 passing config-apply tests, zero failures, 47 pre-existing ignored tests. Both new retained root module and Style copy regressions pass on both profiles.
- Strict OpenSpec validation and physical-adapter policy: passed.

## Third sealed matrix: typed body corrections and next independent refusals

Clean candidate `4732c6d014917114a6a517a00f9a4b80eda7c7c9`, executable
SHA256 `56ea4f2a28854d8d855ed169244486b89ae814659c3c22e3e7c295d50406bbc0`:

| Backend | 8.3.27 root/owned | 8.5.1 root/owned | Manifest SHA256 |
| --- | --- | --- | --- |
| File | pass/pass | pass/pass | `316316cfdaf8f40eb1bf11f44087ca89eedb28ca4933ee99b909b9c2847de275` |
| PostgreSQL | pass/pass | pass/pass | `00274cc897e571ddcccdfb86e875360165daf7a5012f6b7be53a618e4ba71626` |
| MSSQL | safe refusal/pass | safe refusal/pass | `f25c490b3dccbb66790e8c538e82a00531c7f7a6131d1cec66a2e375343d6d0c` |

MSSQL 8.5.1 now passes the first two root states (replacement and inverse
of existing resource bodies); the third `edit-descriptor-apply` correctly
preserves the image on refusal, exposing selection of the unrelated Help
descriptor route. Restoration of omitted root bodies on 8.3.27 now
passes source compilation and strict candidate verification and reaches
the transactional import stage. The bulk attribute guard refuses the
newly restored CommonModule body because no active physical row exists.
Both retained MSSQL owned cohorts still pass all 18 directed states;
File and PostgreSQL again pass all 36 states each and all four negative
controls. The MSSQL root failures are not counted as accepted cases.

Run directories, in the table's order:
`own-retained-resources-sql-4f4e89a95074471c8e5c2084484d521b`,
`own-retained-resources-sql-ab25f22a776d4c07b3978b8eb4d90148`,
`own-retained-resources-sql-fef787da01d4455b9a4a36d2195de819`.
Zero native invocations, verified deletion of every SQL candidate, and
per-case disposable cleanup on all three backends.

## Restore the first CommonModule body and route retained descriptors

The old frozen CommonModule body controls record `Attributes=0` in both
profiles. The whole-source planner now proves that a retained module's
descriptor is versioned, the incoming body is not versioned, and its
physical row is actually absent before assigning the initial body
attribute rule. Existing bodies and every retained descriptor still
require their prior Config row; inconsistent physical/version inventory or
failed retrieval refuses. The same explicitly classified row drives the
bulk and per-row writers; the complete candidate readback and SQL snapshot
and prepared-payload guards remain mandatory.

An isolated retained root resource descriptor cohort with unchanged
version-name membership is selected for the full optional leaf projection
even when the preliminary display comparison finds no restructuring.
Unrelated changed rows are excluded by the hint and still require their
own proof. Descriptor changes are not classified as ordinary body-only
copies by this addition.

- `cargo test --locked -p ibcmd-config-apply retained_root_resource_descriptor_selects_its_own_publication_scope --lib`: 1 passed (both profiles).
- `cargo test --locked -p ibcmd-rs --lib retained_common_module_body_addition_requires_version_and_physical_absence --no-default-features`: 1 passed, including physical/version disagreement and failed read refusals.
- `cargo test --locked -p ibcmd-rs --lib builds_common_module_object_stage_sql --no-default-features`: 2 passed.
- `cargo test --locked -p ibcmd-rs --lib source_stage_batch --no-default-features`: 4 passed.
- `cargo xtask check --base 43fa508bad4f72b437095d87c900aae9c91728af`: 4/4 steps; 478 config-apply tests passed, 0 failed, 47 existing ignored tests. Strict OpenSpec and physical-adapter policy passed.

The complete root MSSQL lifecycle still requires the next clean sealed
live replay; the successful unit checks alone are not the live result.

## Fourth sealed MSSQL root replay and restoration diagnosis

Candidate `0c31949d2713007bd6be308d8a5f9ae9f08c51b6`, executable
SHA256 `097201d493a6dcd025d180236df8148d5689d0ac56465b14599a8e47f2654d5b`.
Run `own-retained-resources-sql-c38a0ddfa63949689346a3bd971dba76`,
manifest SHA256 `605bd6431aea80341ce98f44a5c73b898d21624ac2c495841e497d9d311e53b7`.
Both exact profiles now pass the existing body and descriptor edits and
their inverses, omission, and subsequent restoration at source import.
Both refuse restoration at apply, preserving the staged SQL preimage.
The persisted synthetic snapshots localize the sole unreadable body to
the restored GraphicalSchema: the legacy source staging writer compressed
raw XML when no active row existed, while the measured native physical
body has brace framing. GraphicalSchema is not an untyped raw XML template.
All disposable SQL candidates were dropped (verified absence) and case
scratch removed (28,127,276 inventoried bytes); zero native invocations.

The importer now uses the existing typed GraphicalSchema model compiler for
an absent previous body row, with the same complete source descriptor
context used by initial publication. A present, valid native row retains
the established patch writer; failed retrieval, decoding, or unsupported
prior representations still fail closed. A source-invocation scoped cache
shares the immutable descriptor context across restored bodies and avoids
rescanning the entire configuration for each body. The regression
`restored_graphical_template_uses_native_model_body_without_active_row`
failed before the correction and passes afterwards (1 test, both exact
profiles, four public plain/image/GIF/PNG variants per profile). It binds
the resulting bytes to the independent typed compiler and checks the
GraphicalSchema body validator. A clean sealed live replay is still needed
to establish the previously refused apply state.

Targeted integration of both corrections: `cargo xtask check --base
0c31949d2713007bd6be308d8a5f9ae9f08c51b6` passed all four steps (format,
workspace-crate clippy, root compile check, 479 config-apply tests passed,
zero failed, 47 pre-existing ignored); strict OpenSpec and physical-adapter
policy passed. `cargo test --locked -p ibcmd-rs --lib graphical
--no-default-features`: 2 passed, zero failed. The cleanup-receipt test
module ran 13 tests (12 passed,
one platform-specific skip).

## Fifth sealed MSSQL replay: complete mixed root lifecycle

Candidate `3be9c81357aa04ab6f1b30f3e50cefb0db41ff50`, `dirty: false`,
SHA256 `14fbbcaea5e4572f26ae5c6a8a7c088d6e6b46c485fc700e09da2ed9ac8fe4e6`.
The tools-only follow-up `458552ed6a492653272258f3876fad7a6ace10a3`
refreshes the three exact normalized custody-helper digest pins; the
initial preflight stopped before creating any target when the old pin
differed. The offline receipt suite then ran 14 tests (13 passed, 1 skip).

```text
python -B tools/own-retained-resources-sql.py --backend mssql --scope root-all --binary <sealed> --binary-sha256 <sha> --commit 3be9c81357aa04ab6f1b30f3e50cefb0db41ff50 --execute --confirm-owned-targets
```

| Platform | Directed states | ConfigDumpInfo and source | Negative controls | Steps | Cleanup |
| --- | ---: | --- | ---: | ---: | --- |
| 8.3.27.2214 | 9/9 | exact | 1/1 unchanged | 179 | dropped, verified |
| 8.5.1.1529 | 9/9 | exact | 1/1 unchanged | 179 | dropped, verified |

All nine states on each platform include edit/inverse body, edit/inverse
descriptor, omission/restoration of bodies, membership removal, addition
of bodyless members, and restoration of their bodies. Each checks held
application/schema/cache data, source export and no-op repeat. Both
incomplete Picture imports refuse without changing their preimages. Zero
native invocations; both scratch inventories completely removed
(39,562,888 bytes); no retained scratch in either case. The candidate
build cache was cleaned before the test; 24.2 GiB of debug and 3.7 GiB of
iter artifacts removed, retaining only a 79,066,112-byte sealed executable.

Run `own-retained-resources-sql-2a0db0b2e9204859a9dd95adc9a4fbb9`,
manifest SHA256 `2b970eff7c5f73c53a9849075e118e011843cd617f8291c68f245f2f569aef72`.
This completes the previously failing MSSQL mixed-root cohort; it does
not prove the full #817 application/structure/Role acceptance matrix.

An independent `--backend mssql --scope owned` replay of the same sealed
executable also passes all 18/18 directed states across the two platforms
(nine states and 182 steps per profile, eleven owned Template parent
families). Each source and ConfigDumpInfo comparison is exact, including
omission/restoration and first/member lifecycle; both targets are dropped
with verified absence and the 50,659,126-byte scratch inventory is fully
removed. Run `own-retained-resources-sql-63e601bae8af4599b8a37bbbd1f657d5`,
manifest SHA256 `b7af58c9457675254ca23e6737e711c205c70d6cb5a7da912c5c854f71a8204c`.
The combined MSSQL checkpoint is thus 36/36 directed states, two negative
controls and zero platform source invocations.

## Single sealed candidate, all three backends and both profiles

The same `3be9c8135` executable and pinned fixture `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`
completed the File `--scope all` replay using the independently sealed,
counts-only comparator (SHA256
`4a681297628bd66a1783d16a17be2ed36d72aeca7cace91678ea5079cd27cfed`), then
the PostgreSQL `--scope all` replay. Each matrix uses isolated compact
generated sources, no commercial application and no platform source I/O.

| Backend | 8.3.27 root / owned | 8.5.1 root / owned | Unchanged-preimage negative controls | Steps |
| --- | --- | --- | ---: | ---: |
| File | 9/9 + 9/9 | 9/9 + 9/9 | 4/4 | 202 |
| PostgreSQL | 9/9 + 9/9 | 9/9 + 9/9 | 4/4 | 910 |
| MSSQL | 9/9 + 9/9 | 9/9 + 9/9 | 2/2 | 722 |
| **Total** | **54/54** | **54/54** | **10/10** | **1834** |

All twelve cases completed source roundtrip and repeated no-op checks;
the SQL source and ConfigDumpInfo comparisons were exact in every state.
All eight SQL targets were dropped and absence verified, all four File
scratch roots removed and absence verified, and every case confirmed its
cleanup before the following case. The combined scratch inventory removed
was 247,208,810 bytes (not including the database-server allocation freed
by dropping its databases). All immutable seeds and compact receipts are
retained; zero native invocations. No additional shared or user directory
was removed.

| Run | Manifest SHA256 |
| --- | --- |
| `own-retained-resources-sql-4ccdf954be1942f4a35cb3c5d0b2e39c` (File, all) | `ed54fb7b2779434a03e9c2389c8a9ce7dda5d8b4f8dfdec5263e42b0a7526702` |
| `own-retained-resources-sql-653e0fea5abd45e7b324a42755288bac` (PostgreSQL, all) | `3731f1fc12772fece8b8295e7dfef89e6d45180aa7291851e2a4d06ad7e454a5` |
| `own-retained-resources-sql-2a0db0b2e9204859a9dd95adc9a4fbb9` (MSSQL, root-all) | `2b970eff7c5f73c53a9849075e118e011843cd617f8291c68f245f2f569aef72` |
| `own-retained-resources-sql-63e601bae8af4599b8a37bbbd1f657d5` (MSSQL, owned) | `b7af58c9457675254ca23e6737e711c205c70d6cb5a7da912c5c854f71a8204c` |

This is a complete own-only resource lifecycle matrix for the specified
root and owned-template cohorts, not independent new native parity or
completion of unrelated #817 structural, runtime and command families.
