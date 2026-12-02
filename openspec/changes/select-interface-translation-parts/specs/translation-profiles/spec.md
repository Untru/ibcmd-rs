## ADDED Requirements

### Requirement: Interface parts per target

An interface translation profile SHALL select captions and BSL NStr strings
independently for each target language. A target without an explicit
selection SHALL include both. Preview, writes, and strict diagnostics SHALL
use the same effective selection in EDT and Designer XML.

#### Scenario: Translate different parts for two targets

- **GIVEN** RU selects both parts and RO selects only NStr
- **WHEN** the same interface profile previews, applies, and builds either source format
- **THEN** RU captions and RU and RO NStr values are included and the RO captions stay unchanged

#### Scenario: Refuse an invalid selection

- **GIVEN** an unknown language or part, an empty list, or interface parts in model mode
- **WHEN** the profile is resolved
- **THEN** the invocation reports the invalid input before publishing a tree or archive

### Requirement: Shared and independent language workflows

The CLI, VS Code and MCP SHALL use the same saved interface selection model.
Model conversion SHALL keep its own configured source and target languages.

#### Scenario: Reuse a translation profile

- **GIVEN** a saved interface translation profile and a target language
- **WHEN** the CLI, VS Code, and MCP request a preview for that target
- **THEN** all three report the selected parts and matching inventory

#### Scenario: Localize values before model conversion

- **GIVEN** interface dictionaries address the original tree and a separate RU to EN model profile
- **WHEN** the operator localizes the tree and builds it with the model profile
- **THEN** the archive contains the selected user-facing values and the renamed symbols and references
