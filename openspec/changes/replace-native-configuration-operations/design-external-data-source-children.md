# External data source child graph — #817

The empty ExternalDataSource source adapter currently rejects nonempty
`ChildObjects`. Native export already models the measured child descriptors in
`ibcmd-metadata-model` and their physical vocabulary in `ibcmd-schema`.
Implement the inverse in those boundaries; do not copy the physical layout
into a backend or substitute an opaque vendor-generated record.

Resolve file-owned members against the complete source identity index and
retain inline members in their family-defined physical collection. Select
generated categories, slots and enum defaults by schema names, not by source
object names. All admitted XML properties must be encoded or verified to be
the measured default; the decoder's silently omitted properties must not be
introduced by the writer. Preserve namespace and identity checks on the
existing empty-source path. The source path must not establish a real external
connection; synthetic native controls only define metadata for a hypothetical
external dataset.

Measure a compact generated standalone configuration on each target build
before adding the inverse, compare exact native staged child descriptor
records and exported files, then compare the generated identity and service
state of the native-free apply on File, PostgreSQL and MSSQL. Use the same
source controls for XML and saved CF routes; test missing children, stale
references and malformed generated identities before any publication. No
additional fixed count or byte ceiling is part of this design.
