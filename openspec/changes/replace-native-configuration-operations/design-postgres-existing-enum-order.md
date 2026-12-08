# Reorder existing Enum values in PostgreSQL

The accepted File path (#959) derives retained references and ordinals from
the active and staged Enum descriptors, DBNames, DBSchema, Registry and XDTO.
PostgreSQL uses that projection for one retained permutation. It binds the
existing generated relation under its PostgreSQL transaction and changes the
ordinals of its bound reference rows. Configuration and cache publication
uses the same transaction. The complete original and final typed row sets,
the relation OID and definition, and unrelated data are checked.

A distinct, versioned PostgreSQL recovery artifact binds the held staged
service preimage to the database, exact build, catalog and planned postimage.
Before recovery, the tool rederives the Enum transition from the saved stage
and verifies the entire live metadata and typed row postimage. The inverse
restores the original stage and ordinals in the same transaction; the
existing resident Catalog recovery/finalization route is separate.

The archived [implementation](https://github.com/Untru/ibcmd-rs/commit/15b9567e32bae024d0494286b417bd507d3e9f86)
and [receipt](https://github.com/Untru/ibcmd-rs/commit/12188c0db07498e76e8e7a3184e20ef6f549e49a)
measure the narrow PostgreSQL cohort on 8.3.27.2214 and 8.5.1.1529 with an
authored three-value enumeration. Initial typed publication from #889
provides the test base. Addition, removal, mixed changes and other backend
executors have separate acceptance.
