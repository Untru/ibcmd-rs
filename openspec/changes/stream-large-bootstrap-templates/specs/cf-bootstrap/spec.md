## ADDED Requirements

### Requirement: Explicit budget for oversized binary templates

Ordinary configuration XML bootstrap SHALL honor `--source-file-bytes` up to
32 GiB for BinaryData and AddIn template bodies. It SHALL keep the 32 MiB
default, the 256 MiB ceiling on all other files and the selected total budget.
Oversized bodies SHALL be encoded and verified with bounded buffers.

#### Scenario: A binary template fits the explicit limits

- **GIVEN** a supported XML tree with a 268435457-byte BinaryData template
- **WHEN** the per-file budget equals that size and the tree fits the total
- **THEN** the validated CF includes the complete template row and its versions entry

#### Scenario: A file or the tree exceeds its budget

- **GIVEN** a template exceeding the default or another selected byte budget
- **WHEN** bootstrap reads the tree
- **THEN** it reports the path, observed bytes and effective limit without publishing a CF

#### Scenario: Other files retain the original ceiling

- **GIVEN** XML, BSL or an unrelated asset larger than 256 MiB
- **WHEN** bootstrap is given a larger per-file budget
- **THEN** it refuses the input without publishing a CF

#### Scenario: The template has no matching binary owner

- **GIVEN** an oversized Template.bin without a corresponding BinaryData or AddIn descriptor
- **WHEN** bootstrap validates ownership
- **THEN** it rejects the asset without publishing a CF
