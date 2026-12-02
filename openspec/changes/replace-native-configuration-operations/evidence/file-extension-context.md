# Locked File extension adoption context

This bounded #817 component reads extension facts for main-configuration
admission. It does not stage or apply an extension.

## Shared ownership and admission

The pure registry-envelope and CAS graph readers now live in
`ibcmd-mssql-extensions::{registry,cas}`. Existing root and dump paths retain
adapters/re-exports. The File exporter delegates to the same separately measured
File profile. The existing configinfo decoder remains shared; SQL transport and
fetching were not copied into the File reader. Cargo changes add two internal
path edges, with no new third-party package or package-version changes.

The pure `ibcmd-restructure::descriptor::adoption` reader consumes complete named
packed rows. Raw deflate must end exactly, UTF-8 and brace framing must be valid,
and metadata header fields come from the Rust schema owner. Ordinary tails,
property counts/states, explicit mapping UUIDs and row/header identity are
checked. Quoted text is not scanned as structure; a child header does not make
its ordinary owner adopted. Configuration records retain the existing separate
element/header identity rule and are not returned as adopted owner objects.
Malformed/unsupported descriptors never become an empty adoption list.

`file_apply/context/images.rs` reads named registry cells and physical parts from
the descriptor holding the publication lock. It validates every active CAS
digest, each registry-rooted manifest and all referenced payloads. Staged logical
names must belong to a registered physical-ID namespace and the staged
configinfo; unchanged referenced content comes from active CAS by digest.
Active/staged provenance accompanies the adopted objects. Unknown/orphan,
prepared/NGS, busy schema, unreadable images and adoption of a changed object
remain refusals. The publication descriptor/source binding is unchanged.

File admission calls `visit_file_cas`, not a bounded `StorageImage` builder.
It hashes borrowed packed bytes and verifies complete DEFLATE streams through
8 KiB IO buffers, with the existing cancellation check called between chunks.
Only descriptor plaintext is retained for AST parsing. The shared configinfo
grammar has a separate read-admission policy: counts must match the actual
input fields with checked arithmetic, without staging size/count ceilings.
There is no compression-ratio limit. The string normalizer remains exporter
compatibility code; strict AST adoption is the only admission reader.

## Independently measured service profiles

Six immutable inputs were read: the public native 8.3.27 applied/staged/mixed
extension snapshots, native 8.5.1 empty and ru-empty snapshots, and an existing
owned-create control. Every index was validated against its actual records;
input hashes were unchanged. All four service roles have identical ordered
fields, types, nullability, lengths, precision and record widths across these
inputs. There are exactly two complete observed index profiles:

| Role | Composite profile | Split profile |
|---|---|---|
| ExtensionsInfo | unique `_IDRREFIDX`: `_IDRREF` length 16 | same |
| ExtensionsInfoNGS | unique `_IDRREFIDX`: `_IDRREF` length 16 | same |
| ExtensionsRestruct | nonunique `_EXTENSIONSRE_EXTENSIONSRESTRUCTMAININDEX_BN`: `_EXTDATAID` 16, `_RESTRUCTDATATYPE` 0 | nonunique `_EXTENSIONSRESTRUCT_1`: `_EXTDATAID` 16; then `_EXTENSIONSRESTRUCT_2`: `_EXTDATAID` 16, `_RESTRUCTDATATYPE` 0 |
| ExtensionsRestructNGS | nonunique `_EXTENSIONSRE_EXTENSIONSRESTRUCTNGSMAININDEX_BN`: `_EXTDATAID` 16, `_RESTRUCTDATATYPE` 0 | nonunique `_EXTENSIONSRESTRUCTNGS_1`: `_EXTDATAID` 16; then `_EXTENSIONSRESTRUCTNGS_2`: `_EXTDATAID` 16, `_RESTRUCTDATATYPE` 0 |

The public File codec exposes the exact native uniqueness flag; it does not
invent a separate SQL clustered/primary-key bit. Selection requires a complete
match of all four roles, independent core fields and the ordered full index
definitions, followed by `verify_table_indexes`. A mixed pair, rename, changed
uniqueness/width, extra/reordered index or changed fields is not another profile.
No platform-version/application-name test selects a profile: upgrade history
can preserve an older physical layout.

The complete inventory receipt SHA-256 is
`2ee99599c62006eafdaf35988bf1f7e9b5006ddff5117666b4533191dee9686d`.

## Failing-first and native fixture evidence

The first component RED failed at `adoptions_read=false`, with the pending-state
negative control passing. It used native registry values/CAS payloads in a
synthetic service base solely to isolate fact reading; it was not a claim of
runtime extension applicability.

The untouched native whole snapshots initially exposed the existing longer
FILES-key refusal. Working dependency `060ef848` removes that independently
measured storage-key obstacle; this component does not change its index rules.
The final tests use direct disposable copies of the authentic native snapshots,
with no registry/image transplant. Applied images supply adoption facts for both
extensions and distinguish an independent object from the genuinely adopted
common module. Mixed images supply both active and staged provenance and remain
a busy-state refusal. The public `read_change_context` succeeds on the applied
snapshot through the same held descriptor. Reads leave the entire source byte
image unchanged and create no backup.

Negative native-copy tests cover missing root, hash mismatch, orphan stage
namespace and all unmeasured service-profile edits. Refusal preserves source and
the previous backup. An invalid binary index width is rejected by the typed
writer before it can publish a corrupt source. Separate failing-first tests
prove that truncated/trailing compressed records, invalid UTF-8, foreign owner
headers and malformed ordinary tails cannot disappear as non-adoption. A
localized value list and quoted header lookalike are not metadata headers.

## Validation and remaining scope

Completed component commands include:

```text
cargo test --locked -p ibcmd-config-apply
cargo test --locked -p ibcmd-restructure -p ibcmd-mssql-extensions
cargo test --locked -p ibcmd-dump --lib mssql_dump::extension::
```

The configuration-apply run passed 294 tests with zero failures (six existing
external-oracle/database tests remain ignored). The exporter extension suite
passed 32 tests, including existing native expected-tree comparisons on both
platforms. Individual receipts record exact commands and outcomes.

The public File extension-export CLI suite passed 12 tests. New streaming tests
verify a highly compressible body larger than the legacy 512 MiB payload ceiling
while never retaining its plaintext, a manifest beyond 64 MiB, an opaque identity
descriptor beyond 64 KiB, and 262,145 logical records. These cases do not allocate
a 512 MiB plaintext/image buffer. Cancellation interrupts stream verification;
malformed counts, missing references and stale packed bytes at a repeated digest
still refuse.

Native 8.5.1 populated extension-image/context operation and an end-to-end main
structural publication with installed extensions are not measured here. The
retained File extension fixtures contain common modules/languages, so fact and
identity-gate positives do not establish a catalog/data migration cycle.
Extension apply, adopted-object migration, dynamic folding and overall #817
acceptance remain open. No new platform process, native cache or full corpus run
was launched. The integrated gate and independent review remain merge checks.

Legacy staging/export wrappers intentionally retain their existing resource
policy during this extraction: 64 MiB manifest plaintext/packed-root boundaries,
320 MiB assembled CAS packed budget, 512 MiB payload/aggregate retained-image
boundaries, 262,144 image entries and a 64 KiB opaque identity descriptor. These
are implementation ceilings, not protocol limits. Removing them from the other
#817 routes remains required by the unbounded-configuration goal; this component
does not describe the entire tool as free of limits.

## Descriptor delimiter framing

Descriptor admission uses the common brace owner's `parse_row_strict` policy.
The string/list/token decoder is shared with the existing `parse_row`; the
legacy entry point retains its permissive behavior. The strict policy requires
a comma between values and rejects empty fields and trailing values before
metadata-header interpretation. Quoted empty strings and empty lists are values;
BOM, native whitespace, multilingual strings and doubled-quote escapes retain
their meaning. No size, ratio, depth or record-count ceiling was introduced.

Three permanent failing-first regressions removed the comma after a header's
identity, removed the comma after its name, or inserted an empty adoption-tail
field. Before the correction all three were accepted as ordinary non-adoption
(nine controls passed, three expected-refusal assertions failed). A separate
native whole-fixture regression changes an ordinary descriptor, recompresses
it, rebuilds its configinfo digest references and updates the real registry
root. The public held-session `read_change_context` accepted that fully rehashed
graph before the correction. It now refuses the empty field; the entire source
and previous recovery backup remain byte-identical. The unmodified native
applied/mixed fixtures remain positive image-reading controls.

The corrective validation repeats the full component suites, including the
large streaming/cancellation cases and the public File extension-export CLI.
Its immutable follow-up receipt records the exact commands, results and source
hashes. The remaining acceptance and legacy resource-policy scope above is
unchanged.
