# Local extension registry queries

The native `infobase config extension list` and `info --name=<name>` read
the active registry, not the effective XML/CAS overlay used by export.
An extension staged for its first publication can have a zero active digest;
an existing extension with a prepared change retains its active digest.
Neither case is grounds to read or synthesize a different ConfigCAS image.
A nonempty next-generation registry has different lifetime semantics and is
not admitted by the existing file registry reader; retain that refusal on
all backends until classified by native controls.

Use one bounded decoder for the native extension envelope and a single
formatter for the ten measured labelled fields. The native list orders by
purpose/registry order, `info` uses the exact stored name (not the export
command's case-insensitive match), and an empty list has empty stdout. No
additional logs or invented values are written. In particular a missing
extension is a distinct native failure; optional string fields are empty only
if the measured envelope says so. Security profile decoding must recognize
its explicit encoded string rather than guess from the legacy boolean
interpretation. The complete active digest is rendered in base64.

File reads the extension registry from one locked file reader. PostgreSQL
and SQL Server retain both selected registries under a single read-only
snapshot/held shared read locks, prevent silent row-level filtering, bound
the census before fetching payloads, and reject unclassified physical shape,
duplicate identities, unsupported envelopes or malformed fields. Preflight
and payload belong to the same session and database. Do not invoke sqlcmd,
rac, native ibcmd, CAS export, or a compatibility probe to list metadata.

The existing `mssql-extension-list` report schema and extension writers must
continue to use the shared decoder with their measured bounds. Variable
security profile lengths change the version field offset; any existing
registry version update must take the decoded range instead of replaying
the historical fixed offset. Keep the existing write-route admission rules;
read-only inventory support does not authorize an extension apply or possible
distributed/next-generation transition.

Use small independent native-created controls for both installed builds and
the existing compact prepared/applied/mixed snapshots for regression tests.
The command does not use the platform to operate. Unmeasured mutation,
authentication and remote modes remain explicitly unsupported.
