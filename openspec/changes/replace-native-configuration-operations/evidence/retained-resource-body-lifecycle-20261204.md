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
type and residual asset refusals. The full SQL rerun on the corrected
sealed binary remains to be recorded. Broader #817 acceptance is not
inferred from this source-side correction.
