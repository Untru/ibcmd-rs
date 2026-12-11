# Standalone CF with inline ExternalDataSource functions

The source codec can already export inline functions. Source compilation
currently recognizes an empty ExternalDataSource owner and its three
generated type pairs. Extend admission to the measured inline Function
records in an otherwise empty owner.

Retain the canonical envelope from the original XML while compiling the
host objects. Validate the inline Function identity, metadata namespaces
and the actual XML Schema binding for scalar type names. Reuse the shared
attribute body encoder within the schema-owned Function wrapper. Preserve
the order, ReturnValue and expression text from the source.

The standalone `infobase config import --out` route already compiles the
tree, renders it with the own exporter and checks the complete result
before publishing CF. This change supplies the missing owner descriptor
writer for that route. The separate Table, Cube and DimensionTable graph
has its own source and identity rules, including hidden generated IDs.

Both frozen function controls contain four exported files and a
1,221-byte decoded owner row with SHA-256
`fcab415f5de903c8bb7f60c4cccb9ffe3d25f5d45976c9154d882edd11a2cdcf`.
Archive commit `56807834c` supplies the measured Function wrapper and
expression record. The retained baseline CLI reproduces the original
child-codec refusal on both exact builds with absent output and
unchanged source files.
