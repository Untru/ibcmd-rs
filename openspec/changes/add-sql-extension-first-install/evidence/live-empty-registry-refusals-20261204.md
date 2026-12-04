# Live first-install baseline and refusal controls

Measurement date: 2026-12-04. All targets were isolated synthetic SQL labs.
Only ibcmd-rs read or wrote configuration source. Two blank physical databases
were created and registered through the matching platform's administrative RAS.
No native source import/export was invoked.

The #577 candidate `0d4adbdaec08656d74b442bc34cf663f8e0b8884` staged the
synthetic eight-file main source with strict import verification on 8.3.27.2214
and 8.5.1.1529. Its own first main apply was refused. The separate #817
candidate `14ec97e87394a20fd545fdf5003f2234add7f53e` (clean build, executable
SHA-256 `af411188f435f7dc4badb91675de6d1645648f6fcda312247ef55b13c267d521`)
successfully applied both main stages with an empty PATH. A prepared
8.5.1.1150 lab already had the same active synthetic main configuration.

After reading all three empty extension registries, attempting the existing
ibcmd-rs `config import --extension=CovCombined` route gave:

| Exact build | Outcome | Config | ConfigSave | ConfigCAS | ConfigCASSave | Registry |
|---|---|---:|---:|---:|---:|---:|
| 8.3.27.2214 | Extension not found | 11 | 0 | 0 | 0 | 0 |
| 8.5.1.1150 | Extension not found | 11 | 0 | 0 | 0 | 0 |
| 8.5.1.1529 | Exact SQL write layout unadmitted | 11 | 0 | 0 | 0 | 0 |

These are live refusal controls, not successful publication or data-retention
tests. The candidate's own read-back of the main configuration on each lab
had all eight source files, six byte-identical; the differences were the
grouped ChildObjects order and one file's line endings. There was no active
CovCombined on any target, so its planned data seeding and subsequent
restructuring could not run. The separate 1.2.0.7 → 1.2.0.8 input evidence
provides the acceptance scenario once the first registry/service lifecycle
and exact mutation profiles are proven. No experimental registry writes,
opaque descriptor fabrication, profile aliasing or permission changes were
performed.
