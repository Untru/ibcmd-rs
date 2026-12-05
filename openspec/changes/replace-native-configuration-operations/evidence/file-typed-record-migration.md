# Typed File record migration

This is a crate-private record executor for the shared structural ObjectPlan.
It is not a complete File structural apply or completion of tasks 3b/4a/4b.

## Contract

`file_apply::migration::prepare` takes the held WriteSession, old and new
lossless schema bytes, and `&[ObjectPlan]`. It returns opaque OwnedMutations
with a complete source identity and borrowed `Mutation::Define` values over
owned target definitions and records. Preparation performs no publication.
The outer File publisher must check the original FileSnapshot, semantic plan
and backend context, join these definitions with configuration/service/schema
mutations, then use one snapshot-guarded atomic generation. The helper's
source identity must agree with that original physical preimage.

The helper verifies real source fields and every source index through the
same descriptor before rebuilding. It compares the typed source and target
columns to their lossless schemas, rejects duplicate/missing mappings and
unsupported conversions, and uses named typed source cells or native scalar
defaults. SQL insert strings are never parsed; the tests deliberately supply
invalid SQL text alongside valid typed mappings.

Copied Unicode, decimal text, date bytes, references and NULLs retain their
values. Nullable defaults use the typed owning-table folder predicate. New
tables and tabular sections are empty and require an absent physical identity.
All readback, index and root-descriptor verification remains in the existing
single-generation File writer, including unchanged unrelated pages and the
last source-identity check.

The module has a narrow non-test `expect(dead_code)` while its caller is kept
out of the CLI pending structural-plan integration. No test or behavior is
disabled; the expectation must be removed when the outer publisher uses it.

## Lossless native index projection

The existing SQL renderer truncates declared indexes beyond sixteen keys and
clears uniqueness. The new `schema::declared_indexes_lossless` factors the
existing field/separator expansion before that lowering. The compatibility
`declared_indexes` wrapper still applies its previous SQL rule unchanged.

File definitions now compose that lossless projection with the existing typed
implicit indexes, preserving native main/subtable order and primary indexes.
No File key-count cap or duplicated field-expansion rule is introduced.
PostgreSQL adoption of the helper remains separate work.

## Failing-first and completed verification

- The populated migration test first failed at the unimplemented executor.
  It now combines application migration and a FILES rewrite in one atomic
  publication, checks retained data, added defaults, a new tabular section,
  complete indexes and the exact pre-write recovery copy.
- The eighteen-key regression first read sixteen keys and lost uniqueness.
  It now creates, migrates and reads back the complete native index definition:
  all eighteen ordered fields and prefix lengths, name and uniqueness. Every
  stored entry is verified against the populated records. It separately
  asserts that the previous SQL sixteen-key output remains unchanged.
- Nine targeted migration tests pass. They include 1,024 populated records,
  index/page growth, unchanged unrelated records, malformed mapping/source
  refusals, a corrupt source-index rejection, new-table collision refusal,
  and a late injected publication failure preserving the file and prior backup.
- `cargo test --locked -p ibcmd-filedb -p ibcmd-config-apply
  -p ibcmd-restructure -p ibcmd-restructure-engine`: 545 passed, no failures.
  The one existing ignored test requires a selected disposable PostgreSQL clone.
- All four crates pass all-target clippy with `-D warnings`. Workspace rustfmt,
  the physical-adapter policy guard and strict OpenSpec validation pass. The
  integrated merge gate and independent review follow after caller integration.

## Open evidence and integration requirements

Existing File date cells copy unchanged. A new EmptyDate default remains
unmeasured and is refused; the SQL Server year-2001 literal is not used.
The shared SQL copy list omits generated row versions. Empty source tables
need no row-version value and can migrate; a populated table requiring native
generated RV assignment is refused precisely. No arbitrary RV value is written.
Identity sequences and typed cross-table joins also need their own transition.
Indexed Unicode collation and nullable index-key encodings remain existing
storage acceptance gaps; unindexed Unicode and numeric indexes do not prove them.

A separately labelled small native oracle was attempted after the target tests
and policy guard passed. Even its initial export eagerly allocated session
shard logs: the resource guard detected 339 MB and terminated its process tree;
the final allocation reached 805 MB before termination. No migration or value
measurement completed. Its receipts are retained privately. Automatic approval
review rejected removal of that new cache with `blocked by policy`; no deletion
or alternate attempt ran, and no further native experiment was started.

The only appended policy record is the native `_Folder` column lookup:
`name-special-case`, fingerprint
`fda6ee792bf06a30ab2248095567550625af3854efc06ede6b3f61240e17cfef`, count 1.
This is a typed protocol column, not an application-name exception. All prior
baseline records are preserved.
