# Measured standalone CFE source export (#831)

Exact base `c5348134fc3b59d57867a032317161ee8275a044`.
The pre-existing ordinary CF route refused a legitimate clean-room CFE:

```text
cargo test --locked -p ibcmd-rs --test integration dropin_cli::config_export_file_exports_self_contained_cfe_on_both_profiles --no-default-features
[ERROR] standalone config export --file requires an ordinary configuration CF
```

The failing-first control directly compared the retained native source tree
and the existing direct CFE exporter, then invoked the missing native spelling
with an absent File-context directory. The input was never changed. The first
implementation also confirmed that complete extension writer path recording
was incorrectly coupled to generating ConfigDumpInfo.xml. A standalone CFE
deliberately omits this database-only file. Record the full writer receipt
for a full extension source scope independently of that optional inventory.

## Admission and custody

The held SourceArchive descriptor and strict CFE Archive admission bind all
logical names, complete configinfo source framing, manifest identity, packed
SHA-1 mappings, full graph and payload framing. The standalone typed root
and descriptor readers independently bind root identity, compatibility, root
adoption identity, declared Language/own CommonModule owners and their
portable source names. The existing asset-role registry establishes admitted
module body paths. Unknown owner/body roles, other metadata families, borrowed
modules, case or file/directory collisions and protected/non-ordinary module
payloads are refused before the filesystem writer. The retained Language may
contain an explicitly stored adoption identity; no base lookup is attempted.

The same native CFE source writer renders once into the protected private
payload. Its complete metadata and source-asset receipt and actual file
ledger must equal the independently established path census. In particular,
Configuration.xml is present and ConfigDumpInfo.xml is absent. A sealed
tree and detached base-free source compiler then bind the complete retained
descriptor/body row roster and confirm there is no missing source context.
The compiler performs no database operation. Recheck source file identity
and packed SHA-256, the exact output tree and protected report destination at
the atomic publication boundary. Research overrides are refused.

## Evidence

`cargo test --locked -p ibcmd-rs --test integration dropin_cli::config_export_file_ --no-default-features`
passed all five integration controls. Three independent native source
references are retained in the repository (the database inventory is excluded
according to the measured native file-CFE contract):

| selected target | retained input | native reference | exact source files |
|---|---|---|---:|
| 8.3.27.2214 | `test_extension/input.cfe` | `test_extension/expected` | 4/4 |
| 8.5.1.1529 | `test_extension/input.cfe` | `v85_extension/test_extension` | 4/4 |
| 8.5.1.1529 | `v85_extension_inputs/roots_captions_v85/input.cfe` | `v85_extension/roots_captions_v85` | 4/4 |

Every file name and byte was unchanged from the retained reference; both
`--file` and `-f` work, absent and empty destination forms work, optional
absent File context/data stay absent, original archive bytes stay exact,
and the separate report contains the complete supported source count with
zero failed/opaque rows. The two ordinary-CF integration suites stayed green.

An additional temporary clean-room XML tree from the ordinary 8.5 native
fixture selected ConfigurationExtensionCompatibilityMode Version8_5_1
and maintained a new test Version. It was compiled only with own `cf
bootstrap` at exact target 8.5.1.1529. The existing read-only manifest
diagnostic confirmed storage format 80501; own standalone export reproduced
4/4 authored files and refused the incompatible 8.3.27 request with no
output. This is an own generated control, not a new native runtime oracle.

The corrupt configinfo fixture, borrowed foreign-links extension, closed
module, EPF and ERF wrong kinds, overlapping input/output/report paths,
nonempty destination, and research overrides were refused. The valid native
8.5 root-values fixture includes `MobilePlatformApplication`, whose source
compiler representation is not modeled. It remains an explicit refusal
instead of weakening the detached source-admission check. All refusal cases
checked that no output appeared and the original input/sentinel stayed exact.

The guarded new helper has one empty policy-path registration; no existing
literal allowances changed. No new dependencies, proprietary application
artifact, native executable, real database, licensing/authentication change or
source context from another configuration was used. This closes a measured
ordinary standalone CFE increment only. Other CFE families, borrowed base
context, unsupported root values, EPF/ERF file export, and the remaining
standalone/archive and import cases of #831 retain separate acceptance.
