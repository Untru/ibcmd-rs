## ADDED Requirements

### Requirement: Explicit EDT 2026.2.2 XML-2.20 project profile

The system SHALL carry exactly one bundled project profile
`edt-2026.2.2-xml-2.20` that declares its version axes independently —
`edt.tool-version` `2026.2.2`, `edt.runtime-version` `8.3.27`, `xml_dialect`
`2.20` — together with `edt.project-format=mdo`, a non-empty evidence list and
`status: experimental`, and the profile SHALL be selectable only by its explicit
name.

#### Scenario: Both conversion directions under the new profile

- **GIVEN** an EDT 2026.2.2 project and `--source-profile edt-2026.2.2-xml-2.20 --target-profile xml-2.20`
- **WHEN** `convert` runs without an installed EDT, Java or platform
- **THEN** the XML tree and the report name model `2026.2.2`, runtime `8.3.27` and dialect `2.20`, and the reverse route yields a project carrying the same manifest

#### Scenario: Same-profile unchanged return

- **GIVEN** a native XML 2.20 tree converted to EDT with the new profile
- **WHEN** the resulting project is converted back with the same profile
- **THEN** the original configuration-content files are restored byte-for-byte, and the provenance manifest records the same selected model

#### Scenario: Profile coordinate is pinned by the registry

- **GIVEN** the bundled profile registry
- **WHEN** the new profile is loaded
- **THEN** its identifier, `edt.tool-version`, `edt.runtime-version`, XML dialect and `edt.project-format` are the exact values above, its evidence list is non-empty, its status is `experimental`, and the bundled profile count is updated by exactly one

#### Scenario: No implicit profile selection

- **GIVEN** an EDT project directory whose `DT-INF/PROJECT.PMF` declares runtime `8.3.27`
- **WHEN** `--source-format edt` is supplied without an explicit `--source-profile`
- **THEN** the command exits non-zero before reading the input and lists the supported EDT profiles from the registry

### Requirement: Witnessed EDT series model admission

The system SHALL admit an EDT project model version only when the explicitly
selected profile declares a canonical `MAJOR.MINOR`, `MAJOR.MINOR.PATCH`, or
`MAJOR.MINOR.PATCH+BUILD` version belonging to a witnessed `MAJOR.MINOR`
generation (`2025.1`, `2025.2`, `2026.1`, `2026.2`); it SHALL NOT accept an
unwitnessed series, wildcard, version range, nearest version or a `latest`
fallback.

#### Scenario: Witnessed series and patch builds are admitted

- **GIVEN** a profile declaring `edt.tool-version` `2026.2` or `2026.2.2` (or `2025.1`, `2025.2`, `2026.1` and their patches)
- **WHEN** conversion starts
- **THEN** the declared value passes codec admission and is reported unchanged in the conversion report and provenance

#### Scenario: Unknown EDT series fails closed

- **GIVEN** a profile whose `edt.tool-version` is `2024.2`, `2026.3.0`, or `2027.1`
- **WHEN** conversion starts
- **THEN** it fails with an `unsupported explicit EDT version` diagnostic naming the declared value and the admitted series set, and nothing is published

#### Scenario: Non-canonical spelling or fallback is refused

- **GIVEN** declared values such as `2026`, `2026.2.2.x`, `latest` or an empty version
- **WHEN** conversion starts
- **THEN** each is refused by typed admission instead of being resolved to a witnessed series

### Requirement: Runtime and XML dialect stay coherent

The system SHALL require the declared runtime, the declared XML dialect and the
project's `DT-INF/PROJECT.PMF Runtime-Version` to agree, and SHALL reject any
disagreement before publication.

#### Scenario: Coherent 8.3.27 and 2.20

- **GIVEN** a profile with runtime `8.3.27` and dialect `2.20` and a project whose `PROJECT.PMF` says `Runtime-Version: 8.3.27`
- **WHEN** the project is read or written
- **THEN** both directions proceed and the runtime stamp is preserved

#### Scenario: Runtime and dialect disagree

- **GIVEN** a profile pairing runtime `8.5.1` with dialect `2.20`, or runtime `8.3.27` with dialect `2.21`, or a project whose `PROJECT.PMF` stamp differs from the declared runtime
- **WHEN** the project is read or converted
- **THEN** it fails with a runtime/dialect disagreement naming both values, writes nothing, and no axis is rewritten to satisfy the other

### Requirement: No cross-model relabeling of legacy profiles or projects

The system SHALL refuse to reinterpret a conversion across EDT tool-model
versions: a project carrying `.ibcmd-provenance` from another exact model,
runtime or dialect SHALL be rejected, and the recorded model SHALL equal the
selected model.

#### Scenario: Legacy provenance under the new profile

- **GIVEN** a project whose `.ibcmd-provenance` records `edt_version` `2025.2.3`
- **WHEN** it is converted with `edt-2026.2.2-xml-2.20`
- **THEN** conversion fails before publication, names both models, and the project is not rewritten

#### Scenario: Recorded model is exactly the selected one

- **GIVEN** a conversion performed with a legacy profile on a project written by a current tool
- **WHEN** the project is written
- **THEN** `.ibcmd-provenance` records the selected `2025.2.3` model, the run remains a declared compatibility probe, and no path relabels it `2026.2.2`

### Requirement: Evidence-bound experimental profile

An EDT project profile SHALL be selectable only when it declares at least one
evidence reference; the loader SHALL reject an evidence-free profile with a
diagnostic naming the profile and the missing field, and a profile SHALL remain
`experimental` until dated capture evidence for both directions exists.

#### Scenario: Evidence-free profile fails closed

- **GIVEN** a bundled or external EDT profile with `"evidence": []`
- **WHEN** the profile is selected for conversion
- **THEN** the command fails before reading input or publishing output with an `edt-profile-evidence-missing` diagnostic naming the profile

#### Scenario: Evidence is retained and no unproved claim is made

- **GIVEN** the accepted change and its profile without accepted capture evidence
- **WHEN** the evidence and documentation are reviewed
- **THEN** `evidence/` holds dated capture reports with the exact tool build, input SHA-256, both directions and the refusals, the profile's evidence entries reference them by repository-relative path, and the profile stays `experimental`

### Requirement: Refusals publish nothing

Every refusal above SHALL happen before output publication and before any
infobase mutation; the destination stays absent or byte-identical, the exit
status is non-zero, and `--dry-run` performs the same checks without writing.

#### Scenario: Refused conversion leaves no partial output

- **GIVEN** a refusal from any preceding requirement
- **WHEN** the command exits
- **THEN** the output directory does not exist, no private stage survives, and `infobase config import --source-format edt` creates no database, backup or `ConfigSave` row

#### Scenario: Dry run checks everything and writes nothing

- **GIVEN** `--dry-run` with a valid 2026.2.2 project, and separately an existing destination path
- **WHEN** the command completes
- **THEN** decode, version, runtime, provenance and canonical preflight have run, the workspace is unchanged, and the existing destination is refused with `conversion.destination-exists` keeping its bytes
