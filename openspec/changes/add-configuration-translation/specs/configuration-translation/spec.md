## ADDED Requirements

### Requirement: Translation from EDT and Designer XML

ibcmd-rs SHALL accept a supported EDT project or a supported Designer XML
configuration or extension and apply the same external dictionary project
and logical context rules to equivalent resources. It SHALL offer translated
sources in the input format. The translator and ordinary CI SHALL run
offline without installed EDT, Java or the Language Tool plugin.

#### Scenario: One dictionary on equivalent source trees

- **GIVEN** equivalent EDT and Designer XML trees and an ordered dictionary set
- **WHEN** translation runs on each original source tree
- **THEN** equivalent resources use the same dictionary entries, translated values match semantically, and each translated tree remains readable in its own format

#### Scenario: Two objects share a caption

- **GIVEN** two properties have identical source text and different contextual translations
- **WHEN** ibcmd-rs resolves both properties from Designer XML
- **THEN** it selects the translations for their distinct logical addresses and reports the respective dictionary entries

#### Scenario: Unsupported context

- **GIVEN** a resource address cannot be mapped to a unique dictionary context under the selected profile
- **WHEN** it is encountered during translation
- **THEN** the report identifies the resource and the unresolved context, and an ambiguous edit is refused

### Requirement: Deterministic dictionary resolution

The translator SHALL read UTF-8 contextual and common dictionaries for the
selected translation mode. It SHALL use owner order, configured storage
order and then dictionary project order. The report SHALL distinguish
missing and empty matches, reject different nonempty values at one rank and
identify the selected file, line and logical key. An unsupported dictionary
format or storage identity SHALL produce a diagnostic.

#### Scenario: Reordered eligible storages

- **GIVEN** one contextual entry and one common entry resolve the same source to different nonempty values
- **WHEN** the caller changes the configured read order for the eligible storages
- **THEN** the first eligible nonempty value changes with that order and the report identifies its origin

#### Scenario: Empty value and unresolved conflict

- **GIVEN** a higher ranked entry is explicitly empty and a lower ranked entry has a value
- **WHEN** the translator resolves the corresponding resource
- **THEN** it can select the lower-ranked entry and can distinguish an all-empty lookup from an absent key

#### Scenario: Distinct values at the same rank

- **GIVEN** two different nonempty values occur at the same rank
- **WHEN** the translator resolves the corresponding resource
- **THEN** it reports the conflict and blocks the affected publication

### Requirement: Interface localization

Interface mode SHALL apply measured dictionary translations to supported
metadata, managed forms, BSL resource strings and localized assets. It SHALL
preserve other language variants, identifiers, references and formatting
arguments by default. The CLI MAY apply a Language Tool placeholder mismatch
explicitly for interface translation and SHALL report the mismatch with its
dictionary provenance.

#### Scenario: Apply external interface languages

- **GIVEN** a configuration has English source strings and external Romanian and Russian translations
- **WHEN** interface localization applies both target languages
- **THEN** the target text is present in the translated tree, the English variants remain, and the source tree and dictionary inputs stay unchanged

#### Scenario: Invalid format placeholders

- **GIVEN** default validation is selected and the chosen translation changes required placeholders, or the selected placeholder syntax is invalid
- **WHEN** the operation validates the planned edit
- **THEN** it reports the source location and translation provenance and publishes no translated tree

#### Scenario: Reproduce a Language Tool placeholder mismatch

- **GIVEN** a dictionary supplies well-formed placeholders that differ from the source and the operator requests `--language-tool-placeholders`
- **WHEN** the CLI previews or applies an interface translation without strict coverage
- **THEN** it reports the source location and the dictionary provenance and uses the dictionary value in the requested output

#### Scenario: Refuse incompatible placeholder options

- **GIVEN** the operator requests `--language-tool-placeholders` with strict coverage or model conversion
- **WHEN** the CLI validates its arguments
- **THEN** it reports that the options are incompatible and publishes nothing

### Requirement: Model-language conversion

Model mode SHALL convert supported BSL syntax and model names, beginning with
RU→EN. It SHALL rename declarations and bound references consistently, retain
object and extension identities, and refuse a collision or unresolved required
reference before publication.

#### Scenario: Rename a referenced object in a configuration and extension

- **GIVEN** the engine receives a configuration and an extension containing supported references to a configuration object
- **WHEN** the model planner resolves a rename across the supplied inputs
- **THEN** the new name appears in supported references in both planned trees, and the object identity and extension borrowing relationship are preserved

#### Scenario: Report a blocked single-tree publication

- **GIVEN** a CLI model translation needs to edit its read-only base or an out-of-scope resource
- **WHEN** the operator previews, applies or builds the translation
- **THEN** the shared plan identifies the blocking source path and the CLI publishes no output

#### Scenario: Two model names collide

- **GIVEN** distinct members in one scope resolve to the same target name
- **WHEN** model conversion builds its rename plan
- **THEN** it reports the conflicting members and publishes neither translated sources nor a compiled artifact

### Requirement: Translation preview and build

The CLI SHALL expose a read-only preview with stable locations, lookup
provenance and explicit missing, ambiguous, invalid and unsupported states.
It SHALL support strict coverage and building translated CF/CFE through
existing build routes. Publication SHALL occur only after the requested
output has passed validation.

#### Scenario: Preview and missing dictionary entry

- **GIVEN** a project has a translatable string with no matching entry
- **WHEN** the user previews the translation
- **THEN** the report identifies the missing value without modifying the source, the dictionaries or any output tree

#### Scenario: Build from either source format

- **GIVEN** a supported EDT or Designer XML tree and its external dictionaries
- **WHEN** the user builds a localized CF/CFE through the translation workflow
- **THEN** the artifact contains the translated values when re-exported through the supported platform route

#### Scenario: Build an extension that references inherited metadata

- **GIVEN** a translated extension needs references from the main configuration or generated type identities from a snapshot of the extension
- **WHEN** the CLI builds the CFE with the corresponding `--build-base-source` or `--build-extension-source` XML context
- **THEN** the build resolves the references through the existing CFE compiler while publishing the translated extension and leaving both reference inputs unchanged

#### Scenario: Build a translated extension from the two EDT projects

- **GIVEN** an EDT extension with a declared base project, interface dictionaries, and an adopted information register with absent generated type identities
- **WHEN** the user builds a CFE with the EDT base project supplied through `--base`
- **THEN** the build derives the reference context from that project and creates independent version-4 type and value identities for the adopted register
- **AND** the CFE retains the declared object identities and round-trips without either project being modified

#### Scenario: Strict coverage failure

- **GIVEN** strict coverage is requested and a required translation is missing
- **WHEN** the user applies translation or builds an artifact
- **THEN** the command fails with a location and writes no partial output

### Requirement: Translation command arguments and reports

`translate <tree>` SHALL accept `--source-format`, `--source-profile`,
`--mode`, `--source-language`, `--target-language` and repeatable
`--dictionary-project`. The runner SHALL also resolve saved settings with
`translate --translation-profile <id>`. Per-target interface selection
follows the requirements in `select-interface-translation-parts`.
The command SHALL require exactly one of `--dry-run`,
`--output` and `--build`, with `--platform` required for an archive.
With `--json`, stdout SHALL contain the report on success and on operation
failure. An operation failure SHALL return exit code 2.

#### Scenario: Invalid combination of publication modes

- **GIVEN** the caller supplied both `--output` and `--build`
- **WHEN** the CLI validates the arguments
- **THEN** the CLI fails without publishing any source tree or archive

#### Scenario: JSON report on a failed translation

- **GIVEN** the caller enabled `--json` and validation found a conflict
- **WHEN** the CLI returns the operation result
- **THEN** stdout contains a JSON report and the process exit status is 2
