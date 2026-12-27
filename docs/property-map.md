# Saved owner property controls (#1472)

For the later reconciliation of the 146 historical keys and the tests
of forward and reverse edits, see [Historical property controls](historical-controls.md).
The measurements and source status below describe the original audit.

Run at the revision under test. The base for this measurement is
`1fa26645f5fa5f793979ce12d9eb4ecaf48f7473`. The control gitlink in
[the original experiment](https://github.com/Untru/ibcmd-rs/issues/1437)
and on this base is `e8f9acadd3e3525812bcaa44693cd25e71905404`.

```sh
git submodule update --init --recursive
git rev-parse HEAD
git submodule status
python3 -B -m unittest discover -s tools/coverage -p 'test_property*.py'
cargo build --locked --profile iter
cargo build --locked --profile iter -p ibcmd-dump --example property_slots
dir=${CARGO_TARGET_DIR:-target}/iter
binary=$dir/ibcmd-rs
"$binary" --telemetry --version
digest=$(python3 -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$binary")
python3 -B tools/coverage/property_map.py "$binary" "$dir/examples/property_slots" map.json --sha256 "$digest"
```

Use a new report path, a clean pinned fixture checkout, and the CLI and
example built together above. On Windows append `.exe` to both binary paths.
The example only inspects the pinned CF with workspace libraries. Only the
verified CLI loads or exports, always with `--telemetry`. The scripts work
in temporary directories and do not write to the native reference.
Use `--mode pilot` for a short run that still reads every field but only
executes the five pilot transitions. This mode reports the other operations
as `unsupported`. A structural error such as a changed FieldId or malformed
scalar stops the audit before it writes a report. A recorded disagreement
between the stored value, reference and export blocks both edits of the
affected field in either mode. The report and console count those operations
separately as `unsupported_read`, even outside the pilot. Both edits to
`ClientOrdinaryApplication` also require a verified `Server` value matching
the pilot on the same module. A mismatch on another module does not block them.

## What the controls measure

For each build, compare each top-level `CovTemplate.xml` with its named
`Cov<Property>_<value>.xml` variants in the same folder of `combined/native`.
Keep isolated changes among nonempty text scalars of the owner, excluding
Name, Synonym and Comment. Distinguish wrapper, nested, text and reference
layouts. Of 183 candidate properties, 20 are outside the direct numeric
owner layout. The report lists them under `unsupported_layouts`. Compare
the remaining set against the independent TSV on each build. The same 188
isolated named variants occur in all three profiles at the pinned gitlink.
Compare every profile against `tools/coverage/property_probes.txt` before
choosing the first sorted variant. If a probe disappears, report its path
even when another variant still covers the field. Review changes in the
fixture submodule before updating this list. All root, owner, Properties
and measured scalar elements must belong to the Designer MDClasses
namespace, including during readback. A same-named foreign element fails
the measurement even when its text matches.

The join key is class, FieldId and context. Resolve inherited fields in the
concrete owner's profile. Compare the stored revision and arity before
looking up the named scalar slot. The Report samples use revisions 19 and
20. The 220 Catalog rows use revision 57. CommonForm.UseStandardCommands
lives in `common_form_wrapper.commands` and has no separate FieldId in
the schema. The dash records this gap. Slot positions, class IDs, FieldIds
and XML order are different identifiers.

Each read compares the saved CF owner selected by UUID, the independently
saved XML and the CLI export. The field-specific inventory includes all
top-level objects of the selected class and nested subsystem owners at
every depth. Four nested subsystems contribute twelve reads per build
across the three subsystem fields. Their full paths distinguish children
from parents. Command interface files are not owners. Edit and omission
probes still use only top-level templates and named variants.
Before export the audit checks
the XML paths in each selected folder against `combined/manifest.json`.
Missing or extra owners stop the run before publication, including owners
outside the named variants.

Across all three builds the controls guard five
explicit zeros per field for Catalog.CodeLength and Catalog.DescriptionLength
by exact path. Each field has two zeros on 8.3.27.2214, one on 8.5.1.1150
and two on 8.5.1.1529. These ten values were outside the old dictionary.
Their presence is checked separately from omission.

For an edit use the first sorted named variant's value on the unchanged
owner UUID. For omission remove the same owner's tag. The pilot properties
reuse the saved-CF cases of #1468. Run each operation on a fresh output
with the same immutable base. Results refer to the selected property and
owner UUID. An exact match does not assert equality of the whole tree.
A refusal has a diagnostic and no published CF. A successful edit or
omission still lacks an independent platform witness for that operation.
Do not infer an omitted value from an explicit zero, a successful read,
a different variant's UUID or the converter itself.

## Source boundaries

The original 146 rows and their dictionary were not attached to #1437.
The cited totals do not determine their identities. We keep those counts
separate and label the source rows missing. The named probes yield the
same expanded inventory on 8.3.27.2214, 8.5.1.1150 and 8.5.1.1529.
There is no evidence that simply discarding 17 current fields would
recreate the original 141 non-pilot controls. A different gitlink is
reported independently. Never promote current counts to historical proof.

| Inventory | Classes | Fields | Exact unguarded | Conditional | Missing name | Missing type |
|---|---:|---:|---:|---:|---:|---:|
| #1437 aggregate | 26 | 146 | 69 | 45 | 25 | 7 |
| Named direct scalar probes | 28 | 163 | 75 | 52 | 29 | 7 |

The static comparison uses only observations of the pinned
[MetaTree](https://github.com/gridgt/metaread/blob/41b15a08282eb5bce00e735882f25d35279e2ebe/source/MetaTree.txt).
Look up the exact English `MetadataObject: <class>` and property names,
then the corresponding localized property in the owner's serialization
tree. TSV `line` identifies that node. `conditions` lists enclosing
condition lines, outermost first. No condition is evaluated as a current
platform default. The older Catalog tree ends at revision 53.
For the unmatched names keep the following distinctions.

- Twenty data-history flags have no exact names in the ten affected class
  declarations. Eighteen are inherited. The two Constant flags have their
  own FieldIds. Keep each concrete field separately.
- The module spelling `ClientManagedApllication`, the BusinessProcess
  name `TaskCreatingPrivilegedMode` and the Document names
  `PrivilegedPostingMode`, `PrivilegedUnpostingMode` and
  `ActionsWritingOnPost` are possible aliases, with no automatic binding.
- CommonAttribute.ConfigurationExtensionsSeparation, both CommonPicture
  availability flags and Subsystem.UseOneCommand lack an exact name.
- The Bot flag, four WebSocketClient flags, CommonForm wrapper and
  CommonTemplate field have no exact type. A generic Form or Template
  is not sufficient proof.

The report carries the source revision, per-class and pilot totals and
per-case paths relative to `coverage/<build>/combined/native`. A changed
case names the first differing observation. A missing operation-specific
reference remains unverified even when the edited tag survives.
