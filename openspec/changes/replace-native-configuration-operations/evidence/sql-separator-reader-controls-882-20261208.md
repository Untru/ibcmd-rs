# Live SQL separator reader controls (#882, #910)

The public reader returned both declared separators on real SQL Server and
PostgreSQL connections. Each target contained a synthetic metadata-only
snapshot generated from the existing clean-room #882 declaration recipe.
The Windows executable was built from the code in
`6e60093c421a61a310441212e19f1118b8259424`; its SHA-256 was
`cfe551e053ccf5b7204ab2a1300e70fb4e1c172075b9c0d4980ff3b68dc9ddfb`.
The pinned source revision `29399bb57d406e3c00a6ea7fd4dc3d2afffc1487`
differs from that code by one evidence Markdown file.

| Live backend | Storage profile | Actual prepared rows | Synthetic active rows | Repeated reads |
| --- | --- | ---: | ---: | ---: |
| SQL Server | 8.3.27.2214 | 12 | 12 | 2/2 |
| SQL Server | 8.5.1.1529 | 12 | 12 | 2/2 |
| PostgreSQL | 8.3.27.2214 | 13 | 12 | 2/2 |
| PostgreSQL | 8.5.1.1529 | 13 | 12 | 2/2 |

In every cell stdout contained `ZРазделитель` (independent) and
`ASeparator` (independent and simultaneous), one per line in that order.
The ordinary common attribute was absent. The positive controls had
empty `ConfigSave` stores, and the pending-state controls emitted no
stdout.

## Procedure and custody

1. Generate the same three CommonAttributes as the existing
   `data_separation::tests::fixture` from the public empty configuration
   and common attribute and session parameter templates. The session
   parameters are declarations only.
2. In a unique disposable database, create the empty main stores and
   import the XML with ibcmd-rs. The reader refuses the prepared state
   before emitting names. The actual apply command then refuses before
   physical publication with the missing-system-schema-and-service-
   lifecycle diagnostic. Compare the held active and prepared metadata
   and relation definitions before and after both refusals.
3. Construct the synthetic settled configuration stores in that same
   disposable database. Copy only the generated configuration metadata
   into the empty active store and leave the prepared store empty.
   A prepared-only `deleted` row is excluded. This test setup is for
   the reader; it does not perform physical separation publication.
4. Run the public reader twice. Compare the literal output order and the
   metadata fingerprints and relation definitions before and after both
   runs.

The fingerprints cover every field of `Config` and `ConfigSave`,
including SHA-256 of the binary parts. The schema comparisons cover
column and index definitions. Both comparisons remained stable across
the two refused commands and across repeated reads. The release candidate
ran with an empty child PATH and normal local SQL test authentication.
The controls involve no tenant values, application rows, authorization
changes, opaque service records or native executable.

All nine unique disposable databases and scratch trees from the final
and pilot runs were removed and checked absent. SQL Server data and log
files were checked absent as well. The final four cells reproduced with
the same executable hashes and generated fixture recipe.

## Acceptance boundaries

For #882 this adds a positive SQL transport and public-command control
on both measured profiles, exact output order, exclusion of a common
attribute marked `DontUse`, refusal of a prepared generation and stable
metadata fingerprints. The active store is a complete logical snapshot
for the reader: root, version, versions, the Configuration descriptor,
one Language, three CommonAttributes and four SessionParameters. The
public reader validated the versions inventory and selected typed
descriptors using its normal protected backend path. Only placement of
these generated metadata rows into the fresh SQL active store was
synthetic. This is a settled logical configuration for the read
contract. Physical separation and service history belong to #910.
Exact native stdout was not measured.

For #910 the four actual apply attempts are negative controls. Each
produced the explicit typed refusal and preserved configuration metadata
and the measured schema. First publication, physically separated
relations, service history and repeat or rollback of the real lifecycle
remain open.
