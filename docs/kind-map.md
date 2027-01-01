# Saved examples for the 49 generator kinds (#1476)

Run from the repository root with the local fixture Git objects available.

~~~sh
python3 -B tools/coverage/kind_map.py kind-map.json
python3 -B -m unittest discover -s tools/coverage -p test_kind_map.py
~~~

Use a fresh output name. Pass --corpus PATH for a separate local clone of
1c-fixtures. The report reads the Git link and converter baselines from one
commit, then reads manifests from the linked revision. It does not read
working copies of metadata or invoke a converter. To check each classification
against a local clone of [XDTO_generator](https://github.com/gridgt/XDTO_generator/tree/9d5f43155527ef746134f2b0602a38e510ca5c8b/data/defaults/kinds),
add --xdto PATH. The `xdto` field always identifies the pinned commit.
`xdto_verified` is true only when this run checked the generator against
that commit. A failed check stops the run before publication.
Git lazy fetching is disabled. The default input is
[kind_controls.tsv](../tools/coverage/kind_controls.tsv), a digest-pinned
index of the 49 source files, their blob IDs and normalized provenance.
A dash means a missing collection or exact build.

## Reading the results

| Generator group | Kinds | Evidence still needed |
| --- | ---: | --- |
| positive_versioned | 22 | Check the same minimal input against each target build. The original observation is on 8.3.27.2214. |
| positive_unknown | 7 | Recover an exact build. Six records say bin, including Enum. Interface is a static example. |
| refused | 10 | Reconstruct a valid linked input and isolate each missing dependency. |
| incomplete_versioned | 1 | Obtain a nonempty result for Style on 8.3.27.2214. |
| incomplete_unknown | 9 | Obtain the input, a build and an independent observation. |

Join `inventory` and `profiles[].cases` by owner. Each case describes a whole
object, so `field` is null. B2 counts are in `totals[group][operation]`.
The groups are `all`, the original classification and each owner. The
profile's `summary` counts the kinds and proven variants separately.

The group describes the generator
input. Each read row refers to a direct descriptor in the saved combined
configuration. Nested files are excluded. Configuration.xml and the two
language descriptors belong to the same configuration variant. The read test
is coverage_corpus::coverage_sets_hold_their_baseline. The reference is the
manifest file digest. A row stays not_run until a separate measurement supplies
an observation. no_reference means the inventory found no eligible saved
example. The list missing_witnesses names operations this report cannot verify.
See [the separate property measurements](property-map.md) for edit evidence.

At fixture revision e8f9acadd and converter baseline 28c07aae6, each profile
has 49 kinds with at least one saved example. Among platform-proven variants,
the baseline lists 1080/1080 on 8.3.27.2214, 1306/1307 on 8.5.1.1150 and
1513/1513 on 8.5.1.1529. The excluded variant on 1150 is
CommonTemplates/CovCompositionStandardPictures. These counts describe the
baseline. No converter run or database publication follows from inclusion.

At fixture revision `060e58e4` the combined baselines list 1128/1128,
1306/1307 and 1513/1515 respectively. The two new 8.5.1.1529 forms
belong to #1612. The [stage 1 export measurements](../tests/fixtures/coverage/README.md)
cover 8.3.27.2214 only.

## Reproduce the two control families

Use the [public fixtures at e8f9acadd](https://github.com/Untru/1c-fixtures/tree/e8f9acadd3e3525812bcaa44693cd25e71905404/coverage).
For each case make a fresh disposable directory with just the five listed
files under `input/`, retaining relative paths, encoding and line endings.
Use the native files listed in the set's `manifest.json`. Match their SHA-256
before reducing the tree. Leave the original fixture and the baseline intact.

The historical measurements below used [v0.0.14-alpha](https://github.com/Untru/ibcmd-rs/releases/tag/v0.0.14-alpha)
on Windows, EXE SHA-256 `116e579d6b849571230fb0e2ddcc48b371ab4908ccba7abc1cddfc3e55371b94`.
Record the verified executable's version and digest for a new measurement.
Run the first two conversion commands in each case. Stop at the first error.
For `valid`, `no-recorder` and `no-resource`, repeat on the complete first
export, including its index. Set `IBCMD_RS` to the verified absolute executable
path and `BUILD` to the exact build for the selected case.

~~~sh
set -e
"$IBCMD_RS" --telemetry --version
"$IBCMD_RS" --telemetry cf bootstrap --base-free input first.cf --platform "$BUILD"
"$IBCMD_RS" --telemetry cf export first.cf first --platform "$BUILD"
"$IBCMD_RS" --telemetry cf bootstrap --base-free first second.cf --platform "$BUILD"
"$IBCMD_RS" --telemetry cf export second.cf second --platform "$BUILD"
~~~

Compare all paths and bytes, recording `ConfigDumpInfo.xml` separately.
Verify input hashes before and after the run. Retain the compact comparison
and remove the disposable tree after each case, including failures.

### Report

Use `coverage/<BUILD>/combined/native` on 8.3.27.2214, 8.5.1.1150 and
8.5.1.1529. Keep `Configuration.xml`, both `Languages/*.xml`,
`Reports/CovTemplate.xml` and `SettingsStorages/CovTemplate.xml`. In the
configuration's ChildObjects keep both languages, Report.CovTemplate and
SettingsStorage.CovTemplate in their original order. Edit only the report's
SettingsStorage property. The [generator observation](https://github.com/gridgt/XDTO_generator/blob/9d5f43155527ef746134f2b0602a38e510ca5c8b/data/defaults/kinds/Report.json)
covers the empty reference on 8.3.27.2214.

| Case | Input | Result on all three builds |
| --- | --- | --- |
| baseline | `<SettingsStorage/>` | Five files match the input. |
| valid | `<SettingsStorage>SettingsStorage.CovTemplate</SettingsStorage>` | Five files match on both exports. Only the index changes on the repeat. |
| dangling | `<SettingsStorage>SettingsStorage.NoSuchStorage</SettingsStorage>` | Bootstrap exits 2 with `base_free_compile_failed` and `unresolved reference SettingsStorage.NoSuchStorage`. No first.cf is created. |

On success the report UUID stays `d1c282eb-605b-5a41-8b4e-794d2338ff9c`.
The target UUID stays `13bb5da6-bf0b-51c8-9c19-0037bd07a53b`. The filled
reference is a synthetic edit. An independent native pair is still needed.

### AccountingRegister

Use `coverage/<BUILD>/accountingregisters/native` on **8.3.27.2342 and
8.5.1.1150**. Keep `Configuration.xml`, the language descriptor,
`AccountingRegisters/CovTemplate.xml`, `ChartsOfAccounts/CovAccounts.xml`
and `Documents/CovAccountingRecorder.xml`. In Configuration.ChildObjects
and the document's RegisterRecords, delete the lines for all other accounting
registers. Keep the document and the chart unchanged in every experiment
except for the single recorder link below. The [generator's initial refusals](https://github.com/gridgt/XDTO_generator/blob/9d5f43155527ef746134f2b0602a38e510ca5c8b/data/defaults/kinds/AccountingRegister.json)
used different minimal inputs. Start both negative cases from the linked
baseline to isolate the dependency.

| Case | Single change | Observed CF export |
| --- | --- | --- |
| baseline | None. One resource, one recorder link, ChartOfAccounts.CovAccounts. | All five files match. |
| no-recorder | Remove only the RegisterRecords item for AccountingRegister.CovTemplate. | The document remains. Its empty container becomes `<RegisterRecords/>`. |
| no-resource | Remove only the Resource element and its contents from the register. | The register remains. Its empty container becomes `<ChildObjects/>`. |

All four incomplete inputs produced a readable CF. The second export kept
the empty lists and changed only the index. Check the register UUID
`871264e6-ce17-5ce2-b849-5619f2230281` and document UUID
`68e07f2f-bb93-5113-8f0d-5cd0c8f3f599` throughout.

For a dangling chart control, keep all five files, the resource and
the recorder link. In the register alone replace
`ChartOfAccounts.CovAccounts` with `ChartOfAccounts.NoSuchChart`.
Both builds on v0.0.14-alpha returned exit code 2 and
`base_free_compile_failed` with the unresolved reference. The CLI reported
zero storage entries and no publication. The output CF was absent and
all five inputs were unchanged. The linked controls exported exactly.

The [CLI regressions](../tests/coverage_corpus.rs) check publication for
both a report and an accounting register. Run them on the candidate build.

~~~sh
cargo test --locked -p ibcmd-rs --test integration --no-default-features -- coverage_corpus::report_settings_storage_round_trips_and_rejects_a_missing_target coverage_corpus::accounting_register_bootstrap_rejects_a_missing_chart
~~~

First-publication planning is a separate check. The [planner test](../crates/ibcmd-restructure-engine/tests/bootstrap/accounting_registers.rs)
uses **combined** AccountingRegister.CovTemplate_Bk on **8.3.27.2214 and
8.5.1.1529**. It expects the complete plan to succeed and each isolated
change to fail during planning.

- Clear the document's register link → `accounting register requires one measured recorder`.
- Clear the register's `ChartOfAccounts` reference, keeping the chart → `unbound accounting chart reference`.
- Remove the resource → `unmeasured accounting register member inventory`.

~~~sh
cargo test --locked -p ibcmd-restructure-engine --test bootstrap accounting_register_rejects_a_missing_dependency
~~~

A database run still needs to verify active readback after publication and
compare the active generation, pending stage, schema and unrelated records
before and after a refusal. The CF controls alone do not verify those effects.
