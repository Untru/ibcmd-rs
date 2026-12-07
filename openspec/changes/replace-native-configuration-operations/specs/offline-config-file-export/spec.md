## ADDED Requirements

### Requirement: Offline configuration-file source export

`infobase config export --file=<configuration.cf> <directory>` (including `-f`)
SHALL export a self-contained ordinary configuration CF using the own offline
archive reader and source writer. The selected XML platform profile SHALL
match the existing offline export selector. The command SHALL not open a data
base or launch a platform process. The measured File-context spelling may
include `--db-path` and `--data` without accessing the context.

#### Scenario: Complete ordinary configuration archive

- **GIVEN** a valid self-contained CF and a new or empty output directory
- **WHEN** the user requests file export for 8.3.27 or 8.5.1
- **THEN** the complete source tree and ConfigDumpInfo SHALL be published only
  after strict source receipt validation, and the input SHALL remain unchanged

#### Scenario: Unclassified input or conflicting route

- **GIVEN** an invalid or incomplete archive, a nonempty output directory, or
  database/extension/incremental/archive-output options outside this route
- **WHEN** the user requests file export
- **THEN** the command SHALL refuse before publishing a source tree and SHALL
  preserve the input and any existing destination

### Requirement: Offline self-contained CFE file export

`infobase config export --file=<extension.cfe> <directory>` and `-f` SHALL
export the admitted ordinary standalone extension source using the held CFE
manifest and complete source writer receipt. It SHALL not access a database,
resolve an unavailable external base by guessing, or invoke a platform tool.

#### Scenario: Complete standalone extension archive

- **GIVEN** an admitted complete self-contained CFE and a separate new or empty destination
- **WHEN** the user selects the corresponding XML platform profile and requests file export
- **THEN** the complete source tree SHALL be atomically published, with no ConfigDumpInfo.xml for a standalone CFE; the immutable input SHALL remain unchanged

#### Scenario: Incomplete graph or external reference context

- **GIVEN** invalid manifest custody, unclassified metadata or body, unresolved borrowed/base context, or overlapping source, report and destination paths
- **WHEN** standalone CFE export validates the private candidate
- **THEN** it SHALL refuse before publishing the output and SHALL preserve the existing source and destination

### Requirement: Ordinary configuration output from XML

`infobase config import --out=<configuration.cf> <directory>` (including
`-o`) SHALL compile a self-contained ordinary XML configuration with the own
base-free compiler. It SHALL verify the complete authored source before
exclusive publication of a new CF. It SHALL leave the optional File context
and original source unchanged and SHALL operate without a platform process.

#### Scenario: New ordinary configuration file

- **GIVEN** a complete ordinary XML source directory and a new CF destination
- **WHEN** the user requests output for an admitted source dialect
- **THEN** a valid CF SHALL be published after the strict source comparison;
  its own offline export SHALL reproduce the source content and complete paths,
  preserving ordered XML structure, namespace bindings and significant text

#### Scenario: Ordinary source in a Git repository

- **GIVEN** an ordinary source root with a `.git` control directory or file
  and optional root `.gitignore` and `.gitattributes` files
- **WHEN** the user requests CF output
- **THEN** only the complete configuration source SHALL be compiled and those
  Git control entries SHALL remain untouched

#### Scenario: Failed compilation or unsafe destination

- **GIVEN** an incomplete or inconsistent source, existing output, overlapping
  source/report/output paths, or an unsupported route option
- **WHEN** the user requests CF output
- **THEN** the command SHALL refuse without publishing a CF or changing the
  source or the context

#### Scenario: Independent report failure after CF commitment

- **GIVEN** the report destination passed its final prepublication check and
  a valid CF has already been exclusively published
- **WHEN** a late report-write collision or I/O failure occurs
- **THEN** the command SHALL retain the committed CF, complete successfully
  and explicitly warn that the supplemental report could not be written

### Requirement: Standalone external XML package output

`infobase config import --out=<package.epf|package.erf> <root.xml>`
(including `-o`) SHALL compile the explicitly selected self-contained
external processor or report using the existing own external-package builder.
It SHALL bind the root XML and its named companion source directory only,
verify all of that package's paths and contents by independent own readback,
and exclusively publish the verified new archive. Existing outputs,
incompatible kind/dialect, source references needing a base, unconsumed
source and unsupported context options SHALL refuse without publication.
This route SHALL neither connect to the optional File context nor modify it.

#### Scenario: Complete external package source with siblings

- **GIVEN** an explicitly named external package root XML and its complete
  companion source, possibly next to other unrelated files or packages
- **WHEN** the requested output suffix matches the declared external kind
  and the selected XML dialect is supported
- **THEN** only the selected package SHALL be compiled and independently
  read back with all its source paths/content preserved; existing sibling
  files and File context SHALL remain unchanged

#### Scenario: External package preimage or output refusal

- **GIVEN** a wrong package kind or profile, invalid/unrepresented source,
  changed selected source preimage, unsafe or already occupied destination
- **WHEN** external package output is requested
- **THEN** the request SHALL refuse before committing the new archive;
  a failure of an independent supplemental report occurring only after
  exclusive commitment SHALL warn and preserve the committed archive

### Requirement: Standalone authored local extension output

`infobase config import --out=<file.cfe> <source>` (including `-o`) SHALL
compile an ordinary local extension source tree, on the supported 2.20 and
2.21 dialects, without a database or native process. It SHALL prove the
complete selected source and admitted CFE graph including its configuration
identity and manifest digests before exclusively publishing a new file.
The root's maintained Version SHALL be preserved. A source requiring an
unavailable main-configuration or inherited-object context, an inconsistent
source, incompatible profile, overlapping or occupied destination, or
research substitution SHALL refuse without publication or source mutation.
An optional File context SHALL neither be opened nor modified. All compiler
scratch SHALL remain within the requested private temporary payload.

#### Scenario: Self-contained extension source

- **GIVEN** a complete local extension directory with an authored root,
  independently resolvable metadata and own bodies
- **WHEN** `config import --out=<file.cfe>` is requested on a matching dialect
- **THEN** the resulting CFE SHALL preserve the complete source content and
  paths on independent readback, and repeating the command SHALL not replace
  the existing output

#### Scenario: Unavailable adoption or invalid source and commitment faults

- **GIVEN** a source requiring an unavailable main reference or a corrupt
  source/manifest, a changed selected preimage, or an unsafe destination
- **WHEN** standalone CFE output is requested
- **THEN** the command SHALL reject the unsupported or unsafe request before
  publication; an independent supplemental report failure after exclusive
  commitment SHALL preserve the valid committed archive and warn
