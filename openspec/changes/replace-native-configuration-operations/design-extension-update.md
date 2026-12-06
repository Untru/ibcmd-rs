# Local extension property updates

Native `infobase config extension update` changes the active registry row,
not a CAS manifest, extension metadata, table schema or licensing record.
The saved 27/1529 File controls independently toggle active, safe and
unsafe-action flags, UTF-16 and UTF-8 security-profile strings, and the local
distributed-use flag. A complete 70-table census changes only the selected
registry row. The SQL controls confirm the same final fields. A
data-separation scope transition failed without mutation in the measured
local infobases; do not infer its implementation from that refusal.

Use a typed optional-property request with one shared validated envelope
transition. Preserve the active CAS digest, original metadata bytes,
version bytes, untouched flags and opaque trailer fields exactly. Security
profile uses the observed ASCII byte or UTF-16LE counted encoding. Set the
inner prior-rowversion stamp from the protected selected physical row,
not a guessed counter. A File records object counter advances once; the
selected row retains its original creation-version half and receives the
next object counter in the modification half. PostgreSQL increments the
selected version once, and SQL Server assigns its rowversion. The native
update time becomes the backend's measured logical zero date. Treat the
requested same-value state as an own no-op until the native repeat epoch
is independently measured.

Accept named, local, settled active registry entries only through the
existing strict envelope/layout readers. Resolve complete active CAS
custody, refuse live next generations/staging/restructuring and ambiguous
names or rows. File uses one bound write session and the existing verified
multi-table replacement/backup primitive, validates the registry and
generation before mutation. Each SQL path uses one protected session,
ordinary native relations, explicit table locks and exact selected predicate;
disallow triggers or row filtering and verify the entire registry
postimage before commit. Nonselected fields and rows stay exact. Preserve
CAS graph content including opaque descriptor, metadata, `_YearOffset`,
Params and application data, and do not invoke any platform. Server and
infobase-authenticated mode remain separately refused. An unclassified
stage, scope or physical generation fails before publication.
