## ADDED Requirements

### Requirement: Identify the compiled candidate before parity runs

The standalone binary SHALL expose a `build-info` command that reports its
package version and optional source commit and dirty state captured at
compile time. Missing provenance SHALL remain explicitly unknown. Runtime
environment variables SHALL NOT change the reported compiled identity.
The existing version command SHALL keep its output. This command SHALL NOT
discover or invoke Git, the platform or a database at runtime.

#### Scenario: Compare a built candidate with its immutable source receipt

- **GIVEN** the builder supplies a full source commit and dirty-state flag
- **WHEN** the built binary runs `build-info` without installed tools
- **THEN** its JSON reports those compile-time values and package version
- **AND** changing the runtime build variables does not change that report

#### Scenario: An unlabelled development build

- **GIVEN** no source identity was supplied during compilation
- **WHEN** the binary runs `build-info`
- **THEN** its unknown fields are JSON null rather than an inferred commit

#### Scenario: Preserve version compatibility

- **WHEN** the binary runs `--version` or native `infobase --version`
- **THEN** the existing version output remains unchanged
