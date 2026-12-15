# Replace native configuration operations

## Why

Issue #817 requires the complete File, PostgreSQL and MSSQL configuration
cycle to work when the platform's `ibcmd` is absent. Staging `ConfigSave`
and exporting its completed overlay do not prove that the database schema
or its service information has been applied.

The current File and PostgreSQL command routers refuse apply. MSSQL has
an own apply for measured classes, but still refuses other structural and
recovery states; extension routes also require the external `rac` program.

## What changes

- Record the command/backend and process-dependency audit, including commands
  that are refused rather than secretly delegated.
- Start with an atomic multi-table publication primitive in `ibcmd-filedb`:
  one locked descriptor, one work copy, complete verification, one publication
  and one pre-operation backup for all selected CONFIG-family tables.
- Retain the single-table API on the same publication path.
- Replace normal CF database-load resource quotas with checked Source
  accounting, and convert complete measured archive versions maps before
  staging across all three database backends (#877).
- Keep the complete backend-independent apply plan, File/PG executors and
  remaining MSSQL classes as open acceptance work. This first increment does
  not enable `config apply` for File or PostgreSQL.
- Extend the measured main-configuration export-query contract to
  PostgreSQL using its protected row reader, shared inventory and
  selected-object writer rather than a separate backend format.
- Preserve release boundaries, baselines and all mandatory checks. A refusal
  remains a refusal, not a completed independence requirement.

### Common forms in the initial configuration (#817)

Include verified common form descriptors and their measured managed
bundles in the shared File, PostgreSQL and SQL Server first-publication
plan. A successful stage alone leaves the active configuration unchanged.

### Reimport of the complete active ordinary configuration (#817)

A direct export followed by a full XML import may retain the active
generation. The File and PostgreSQL publishers need to distinguish an
identical, complete preparation from a collision that changes storage.

Also classify the three-row SQL Server service refresh observed on
8.5.1.1529 separately from a full same-generation reimport.

### Spreadsheet publication (#817)

Allow first publication and validated copies of ordinary common spreadsheet
templates. These source fixtures already stage and export, but active
publication currently refuses the declared template type.

### Common data composition schemas (#817)

Allow first publication and verified replay of ordinary, framed common
data composition schemas. The existing writer already stages these bodies.

### Graphical and empty common templates (#817)

Promote validated graphical schemas and retain declared common templates
that have no body. These inputs already survive staging and export on both
supported dialects. They currently stop the entire first publication.

### Data processor tabular sections (#1138)

An ordinary DataProcessor with a tabular section can pass import and CF
export but fail its first application. Include the section, its declared
attributes and generated types in the shared first-publication plan for
8.3.27 and 8.5.1.

### Business process tabular sections (#1139)

First application rejects a BusinessProcess with a declared section even
after import succeeds. Publish the section and its Boolean column on
8.3.27 and 8.5.1, retaining an optional enumeration choice parameter.

### Predefined characteristic chart data (#1140)

A chart can retain its predefined tree through a CF round trip and still
fail first application. Bind the tree to its declaring chart and verify
the resulting records on 8.3.27 and 8.5.1. Keep the two original
inconsistent inputs separate from the valid hierarchical control.
