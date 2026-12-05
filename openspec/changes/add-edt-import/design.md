# Design: Direct EDT project import

## Fail-closed preflight boundary

Before opening a `.1CD` file, creating an infobase, or connecting to SQL Server
or PostgreSQL, `prepare_edt_import_stage` validates the explicit EDT profile
from the bundled profile registry, reads the complete EDT project via
`ibcmd-edt::read_directory_project`, runs `edt_to_xml` (supporting both
provenance-bearing and pure typed EDT projects without `.ibcmd-provenance`),
validates canonical metadata via `validate_configuration`, and verifies the
ephemeral staging tree (`conversion.verify()`).

Any unknown project file, unknown profile, syntax/schema error, or lossy
conversion aborts with the offending file path before touching `ConfigSave` or
creating any backup/database files.

## Ephemeral staging and backend reuse

The verified `DirectoryConversion` owns a private temporary staging root
(`stage_root()`) that is passed into the existing File (`.1CD`), MSSQLServer,
and PostgreSQL `import_config` pipelines and deleted automatically when the
handle drops. No XML files are written into the user's EDT project or published
to a user-specified XML directory.

## Scope and limitations

- Supported targets: File (`.1CD`), MSSQLServer, and PostgreSQL main
  configuration imports (`infobase config import` and `infobase create --import`).
- Partial file imports (`infobase config import files`) and extension imports
  (`--extension`) reject `--source-format edt` explicitly until EDT extension
  project conversion is evidenced separately.
