# Retained FunctionalOption membership and Boolean Location proof, 2026-12-04

This increment implements the closed membership/Location proof described in
`design-functional-option-membership-location.md`. It does not claim native
same-stage parity or full task 6-fo-store acceptance before live SQL checks.

## Failing-first evidence

On clean candidate 6a180047465f4ef2cfa6854b5aa75520618dbb99, the compact
3.46 MiB File source imported removal of its sole FunctionalOption correctly;
ordinary apply refused S1 and preserved the full staged image SHA-256
`06ddba2e9301e2eef61718deca743077cef280749845a7e6cd498f35ab9dbea0`.
The actual retained lab image is
`fo-membership-red-79f48341842244eca7a86d1d0e862f50`.
The permanent synthetic positive test independently failed on the prior
code for `FunctionalOption membership addition requires its own store/cache
transition`, before changing any production code.

## Proof

The closed graph binds each affected old/effective declared store identity,
exact unchanged Constant/InformationRegister resource owner descriptor,
lowered single Boolean type (including defined-type context), unique DBNames
allocation and NamesTables mapping, and exact published DbSchema Boolean
value field. The expected physical definitions include allocated register
slice relations as applicable. This logical proof never admits publication
alone: File and PostgreSQL verify the actual tables under the held exclusive
publication session/transaction; SQL Server verifies the target catalog at
planning and again under its generated transaction-held table/structure
guards. There are no application row writes in the option transition.

The complete old and effective inverse maps are computed from all declared
options and source-bound registry order, including first/last option
membership, preserving packed unchanged payloads and exact prior cache
verification. Removal also refuses any effective raw descriptor reference
to a removed option identity, including invisible/noncache references.
Other retained fields and unrelated changes remain independently guarded.
The lightweight membership/Location hint keeps Content-only operations
from acquiring a second full descriptor-graph/store census.

## Local checks

- Compact planner graph uses public generated Language, Catalog, Boolean
  Constant, a nonperiodic InformationRegister with one Boolean resource and
  a string dimension, and optional FunctionalOption. Six transitions per
  profile (12 total) covered first/last option add/remove against each
  store and Location switching in both directions; exact expected complete
  inverse cache, held-store requirement, unchanged physical schema,
  PostgreSQL portable plan and SQL Server generated guard all passed.
- Both-profile rejections for non-Boolean resource, wrong metadata family,
  aliased DBNames allocation, retained typed reference to removed option,
  absent/drifted physical census, source/cache preimage remained fail closed.
  The Content-only regression still passes.
- Actual `cargo test --locked -p ibcmd-rs --test integration
  file_infobase::functional_option_membership_and_location_preserve_populated_boolean_stores
  --no-default-features -- --exact` **1/1 passed** (both exact platform
  profiles). The test creates only a small owned File DB, writes one true
  Constant row and two distinct ordinary register rows through the held
  test-only File writer, then performs own first-option add, simultaneous
  Location and Content edit, wrong resource refusal with exact staged image
  preservation, last-option removal/inverse, full source readback,
  exact DBNames/cache, original physical field/index/data equality and
  no-stage repeat. Programmatic inputs have only five baseline XML files,
  six with the option. No platform or application configuration is used.
- Full config-apply before the schema vocabulary-only policy correction:
  393 passed, 15 existing ignored; full bootstrap 211 passed; affected
  crate clippy all-targets `-D warnings` passed. The new guarded module's
  independently inspected inventory is exactly `occurrences: []`; the
  baseline change appends only its empty file record, all prior bytes
  otherwise identical. Physical-adapter guard passed. Strict OpenSpec
  validation passed. The final four targeted FunctionalOption tests passed,
  including four multiple-option membership forward/inverse transitions
  across both profiles, preserving the other option's complete cache
  contribution. Final clippy for config-apply, restructure-engine, schema
  and restructure, all targets `-D warnings`, passed. Integrated checks
  remain required.

The compact own-only SQL runner `tools/own-functional-option-stores-sql.py`
reuses the existing exact candidate/hash and owned SQL custody guards. Dry-run
binds four backend/profile cases (one DB per case; no frozen application
base, no native executable). Generator preflight produced five files and
25,480 bytes of baseline XML on 27 and 26,446 bytes on 1529; the option
descriptor adds 1,279/1,334 bytes respectively.

## Sealed actual SQL matrix

The exact integration commit `baf5456f424b794d3b8efadbfc28864b6447a1a2`,
clean build and SHA-256
`76c46c8c8c02a56c3a4a8972bedc8b3a8016c9c1a99982f01d78a1252eec0b62`,
passed all four compact own-only cases (MSSQL and PostgreSQL on both
profiles). Each own-created database performed baseline import/apply/export,
first FunctionalOption addition, simultaneous Location + Content migration
to the retained register, last-option removal and no-stage repeat, with
exact source readbacks, complete held physical catalog, application rows,
DBNames, complete inverse cache and registry preservation/projection. Exact
custody checks verified all four disposable databases were dropped and absent.
No platform invoked. Immutable complete manifest
`own-functional-option-stores-sql-90d3b6b1f68847dea8a6bfe55b54f2d7`,
SHA-256 `62e0ec14e50fbb27cc71cae53741030595bfc49074b2e3651c956792c100f1ef`.
The SQL application rows are the own-initialized empty/register and default
Constant state; the permanent File test independently proves preservation of
the populated Boolean stores. No new native same-stage SQL parity is claimed.
