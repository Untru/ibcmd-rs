# First-configuration service-cache generation

Historical measurement: 2026-12-01, native platforms 8.3.27.2214 and
8.5.1.1150, SQL Server 2025. The candidate create/import executable was
the published v0.7.0 Windows artifact, SHA-256
`114dba8651455e1ae69f15276b66fd6922c6a8cc3d206812adaef6b181469ed5`.
Candidate processes had empty PATH and no native-discovery variables.
Native apply was a separate reference operation on disposable synthetic
databases, never a fallback in the candidate implementation.

## Inputs and independent observations

The 8.5 source was the tracked synthetic `file-infobase/tiny-source`.
The 8.3 source combined tracked `empty-xml-8.3.27` with the same synthetic
CommonModule in XML 2.20, retaining the 8.3 configuration and language
identities. Source import verification remained enabled; the unused 8.5
palette namespace was removed from the 2.20 module XML to match that
dialect's native output. Both sources contain one language and one common
module. No typical application's objects were copied.

Each reference sequence was own create → own import → full table snapshot
→ native exclusive apply → full table snapshot → native apply again → full
table snapshot. Both native applies and repeats returned 0. Each exact
disposable database was dropped after checking both physical file paths.

Both profiles retained all 72 physical tables. Config grew from 0 to 7
rows and ConfigSave became empty. Params gained 16 service-information
rows and siVersions; Files gained MobileVersions.dat. The 15 non-registry
service bodies are identical between profiles after inflation. Registry
differences are the configuration/language identities and metadata names
of the corresponding synthetic source. Both full post-apply snapshots
were byte-identical to their repeated-apply snapshot.

An additional independent variant on each platform enabled CommonModule
Global, ClientManagedApplication and Privileged, selected DuringSession
return-value reuse, enabled the configuration's IncludeHelpInContents and
used Russian ScriptVariant. Configuration, language and module synonyms
contained both `en`/`ru`, ampersands and quoted text. Source import
verification and native apply/repeat succeeded. All fifteen non-registry
cache bodies remained byte-identical to the corresponding default case.
The changed registry is checked independently by its inflated SHA-256:
`443fb74d20e12048602b4de99c732f27beaaf8ec424306c4dee7976ec686208f`
(8.3) and
`7beb9cfb4aa64801ffa17931596de01db6041526ff336da370fd118ed3942672`
(8.5). Both repeated snapshots were again identical. These are measured
variants, not a claim of exhaustive property-combination coverage.

| Reference | Before snapshot SHA-256 | After/repeat snapshot SHA-256 |
|---|---|---|
| 8.3.27.2214 | `5a55f8f4d8270cf20bcf07e91646514d409c962a0c791fee49a65d782123f1a6` | `662950fa166c20a05912076636ef45a879dcc1b2a726ca83b94150e44d4f4a49` |
| 8.5.1.1150 | `2335b599327920af4f8627696d34ea91476a978cdcd8f047f24a6020539dd9aa` | `b9f53d9fb3f973311122e1810ba37bb7de2caa7ce1f5603345f6665090b85221` |

These private snapshot identities bind the oracle receipts. The snapshots
and native work directories are not repository fixtures.

## Implemented portable component

`ibcmd-restructure-engine::restructure::bootstrap` creates the initial
service rows, siVersions and MobileVersions.dat for a configuration of
languages and common modules. Root facts reuse the metadata model's
validated properties decoder. Registry traversal uses the shared XML
metadata order: raw storage-collection order puts CommonModule before
Language, whereas both native registries put Language first. Declared
module assets remain unchanged, including protected payloads; unknown or
orphaned rows are refused. Names belonging to an existing application,
existing service caches, and a nonempty Config cannot enter this bootstrap.

Declared module bodies are checked using the existing raw-text/container
codecs before entering the plan. Container text is retained as bytes, so
protected payloads need not be interpreted as UTF-8. A malformed byte row
failed the new regression test before the framing check was added; both
accepted encodings and a non-UTF-8 text container are covered.

The generated 16 inflated cache bodies, including both profile-specific
registry results, are checked against the independent native hashes in
`crates/ibcmd-restructure-engine/tests/bootstrap.rs`. Every cache receives
a version entry; explicit generation IDs make the entire plan reproducible.

The plan explicitly preserves platform licensing records, instance
identities in ibparams/locale and platform host descriptions in
DbCopiesInfoBaseUse. The native reference also changes that housekeeping;
the generator neither copies signed opaque values nor invents their
licensing semantics.

## Acceptance still open

This is a portable metadata/service generator, not an executor or proof of
the complete apply cycle. Physical schema and service generation for the
other metadata families, real backend publication and application-startup
checks remain work under #817. They must be implemented and verified;
promotion of Config rows alone does not satisfy that acceptance.
