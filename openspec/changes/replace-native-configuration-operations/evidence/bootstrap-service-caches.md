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

## Initial catalogs and documents

Eight additional independently measured first-apply cases use only public,
synthetic Coverage metadata XML: an empty Catalog, an empty Document, one
of each, and two Catalogs plus one Document, on each supported platform.
Own create/import run with the native executable absent from PATH; native
apply and repeat are separate reference steps. Every step exited zero,
every after snapshot exactly equals its repeat snapshot, and all eight
owned disposable SQL databases were dropped successfully.

| Profile | Metadata | Reference | Tables before / after | Final DBNames counter |
|---|---|---|---|---|
| 8.3.27.2214 | Catalog | `9b05558a` | 72 / 73 | 55 |
| 8.3.27.2214 | Document | `afecf230` | 72 / 73 | 54 |
| 8.3.27.2214 | Catalog + Document | `a5896b33` | 72 / 74 | 56 |
| 8.3.27.2214 | two Catalogs + Document | `4f1502f7` | 72 / 75 | 58 |
| 8.5.1.1150 | Catalog | `078eebb0` | 72 / 73 | 55 |
| 8.5.1.1150 | Document | `0c87eed0` | 72 / 73 | 54 |
| 8.5.1.1150 | Catalog + Document | `3d949a46` | 72 / 74 | 56 |
| 8.5.1.1150 | two Catalogs + Document | `163caa41` | 72 / 75 | 58 |

The metadata traversal allocates all main-table numbers first, reserves a
number per Catalog and allocates the `Consts` singleton name even without
Constants. Language/CommonModule-only configurations do not allocate it.
The initial property cache inserts global properties after the metadata
walk. The complete known insertion history allows exact hash-container
ordering; incremental insertion's approximate ordering is not used.

The second component constructs real physical tables using the existing
schema and physical-table model. It constructs NamesTables, TypeIndex,
OwnerMap, TypeSets, HelpProps, presentations and XDTO from their typed
models, without fabricating an old configuration or predecessor. The table
entry and XDTO block writers are shared with existing incremental callers.
All sixteen inflated SI rows match independent native hashes in all four
mixed-family cases, and all generated schema-entry hashes match both
profiles. A separate private comparison seeded the plan with the actual
before service schema/names: its full resulting DbSchema and DbNames models
are equal to native after in all four mixed-family cases. The full
canonical schema hashes are:

- one Catalog + Document: `7b80b481c29caee39b375ce9480e171431e6bd16a7fe11cd31d667c46afb0de5`;
- two Catalogs + Document: `2dd61bdd997e9cf3debfb1c2d4787a6950c28ab823326518b186298915cb8543`.

This is initial generation only. Attribute/tabular-section caches, other
families and additional object assets remain explicit errors until their
complete rules are implemented and verified; the planner does not report
them as successful configuration promotion.

## Service-row admission

A failing-first regression reproduced that the public planner accepted a
`ConfigSave.version` containing only byte `42`. Admission now checks a
complete raw-DEFLATE stream for required service rows, each admitted
metadata descriptor, DBNames and compressed module containers. Truncation
and trailing compressed bytes fail before a plan is returned; decompression
uses bounded streaming chunks without a document-size cap.

Portable typed `version`/ordinary `versions` readers validate the entire
structured record, known format identity, counts, UUID syntax, duplicate
features and duplicate names. The metadata-model writer and reader share
`version_storage_format`; admission also checks descriptor compatibility,
selected profile and feature IDs against the existing platform registry.
The ordinary initial versions inventory binds every descriptor and present
asset. Required root/version/versions rows must physically exist, but
native maps may omit their embedded service-version entries.
Absent optional module bodies stay optional when the map agrees.

The tracked native Linux 8.5.1.1150 `tiny.1CD.gz` fixture provides a
reader counterexample to the writer's format choice: its compatibility is
80501, format is 216 and feature list is empty. Admission accepts that
proven legacy representation on the 8.5 profile without rewriting it; the
writer continues to choose its existing format. The writer's selected
format is not an exclusive reader rule. Both a direct service-reader test
and the public bootstrap-planner test cover this native representation,
while the 8.3 profile still rejects its newer compatibility.

All twelve completed SQL reference runs accepted the own-import writer's
expanded map: declared count equals all pairs (including the generation
pair), and named entries cover every stored row. Those runs do not prove
that native-produced maps always include embedded services. The unchanged
tracked native Linux `tiny.1CD.gz` is the counterexample: its map omits
root/version/versions. The reader accepts both proven forms while refusing
missing descriptor/body versions and unbound rows. Virtual nested entries
and dynamic updates still require classification when those families are
implemented; this parser does not discard or invent them. A validated empty `deleted` stage
marker is consumed by the portable publication kernel, with the original
snapshot still fingerprinted, before calling this initial planner.

## Descriptor and script-asset admission

Further red-first regressions demonstrated that positional ObjectFacts
alone was insufficient admission: swapped descriptor identities, an unknown
Catalog record tag and an unknown root-envelope tag were accepted. Initial
admission now builds the shared name index from all declared descriptors,
checks stored identities and runs the metadata-model decoder for physical
families before using their positional facts. Every admitted physical object
must receive a planned table name. Root-v2 framing is checked in full with
the shared text splitter retaining its trailing empty signature field; a
known opaque signature field is retained rather than interpreted or forged.

Catalog and Document ObjectModule/ManagerModule assets now use their
existing SourceAssetRegistry routes and module codecs, the same roles the
incremental create planner already treats as unchanged payloads. Both
profiles test all four declared object/manager routes, unchanged payloads,
unchanged schema/names and all sixteen unchanged cache bodies. Protected
module payload handling keeps its existing byte-preserving behavior. This
step uses captured references and existing codecs; it creates no new native
session or database.

## Initial managed common forms

The existing tracked `default-button.1CD.gz` fixture is a native Windows
8.5.1.1529 reference (see its fixture README). Reading it through FileDb
and planning its complete unchanged initial stage reproduces **all sixteen
SI bodies byte for byte**, including the common-form registry flags and the
form-type HelpProps entry. No native executable or new database is used by
this regression. The source bytes remain in the already tracked fixture;
no extracted native tree or blob is added to the repository.

Form-type codes reuse the descriptor writer's schema-owned table. Registry
flags come from checked logical IncludeHelpInContents and
UseStandardCommands properties, rather than a default-only cache template.
The managed form bundle is required and retained unchanged. An ordinary
form, nonempty ExtendedPresentation/Explanation service state, and asset
roles without implemented service semantics remain explicit errors.

A failing-first case showed the tolerant reader accepted a known container
revision with an unknown layout (`{4,{999},""}`). Initial publication now
uses a separate complete-envelope admission entry point. Its schema
accounts for both the actual source writer's seven fields and the native
record's ten fields. The 22,646-form census documents revision-three/49
and revision-four/49/50 native envelopes; the public Windows fixture adds
revision-four/59. Existing root child/trailer readers and the 59 converter
validate their framing; named section readers check counts, records and
attribute-tail bounds. Unknown or incomplete envelopes, roots, sections,
non-initial footer state and trailing bytes fail before a plan is returned.
The exporter reader retains its previous tolerant contract. This envelope
gate does not claim a new independent validator for every retained UI
property payload.

A positive regression compiles a clean minimal Form.xml through the actual
source writer, verifies its seven-field record, and admits that record
without rewriting it. Negative regressions cover the missing bundle,
invalid compressed framing, incomplete known root, unknown root, section
count under/overruns, unknown footer state and extra/trailing fields.

The Windows reference's generated TypeIndex is empty, and its TypeSets
body matches the existing Windows SQL 27/85 references exactly (SHA-256
`53868d60053416cd1d325fe324998e0a8212f85a7aacc54d41e0b6f3baa6a755`).
The tracked Linux tiny fixture contains the same twenty-six empty sets
in a different order. That difference is retained and reported, not sorted
away or hidden by a profile guess. The measurements establish same-OS
Windows equality; platform/ABI initialization as the cause of Linux order
is an inference, not a proven protocol rule.

## Required managed-form root prefix

A fresh review found a framing defect in initial form admission: the source
writer's minimal root 50 contains 48 members, yet replacing it with its
marker, a zero and its last 24 or 25 members passed both `parse_complete`
and the bootstrap planner. The exporter-oriented suffix locator found a
plausible child count without requiring the header preceding it. The red
regression reproduces the accepted truncated record through both APIs.

Initial admission now uses a schema-owned prefix model. The required fixed
header has nineteen typed members, including the settings-storage UUID and
localized title record. Its declared property-pair count determines the
Events/CommandSet record positions; the root AutoCommandBar presence flag
then determines the child-count position. Every declared child pair must
fit and contain a nonzero class UUID and a complete record. Only the footer
starting at that exact derived boundary is checked through the existing
49/50 footer schema. The 59 reader still validates/down-converts only a
temporary representation; stored bytes remain unchanged. The exporter's
tolerant suffix locator retains its existing contract.

These positions come from `format_form_base_free_template`, the existing
property-bag/settings-storage/trailer schemas and retained native layouts.
The title slot is shared with the existing exporter consumer. There is no
minimum-length heuristic or fixed child-count ceiling: schema tests cover
both root markers, zero/one/twenty-one property pairs, either command-bar
presence and 201 child pairs. Truncated required members, incompatible
member types, impossible counts, nil child-class identities and extra or
missing framing are rejected. The source writer's actual seven-field
containers, with and without a root command bar, and the tracked native
Windows ten-field 59 container remain positive regressions.

A read-only framing audit used all 86 tracked CF/CFE inputs, the user's two
combined Coverage CFs and form bundles selected from the retained File
database by the existing typed metadata name readers. It checked **759**
recognized roots: **755** root 50 and **4** root 59, with property-pair counts
0/1/3/4/5/21. All passed the required prefix and exact footer boundary. No
49 record was found in these retained inputs; the 49 prefix is covered by
the shared documented schema and clean-room model tests, rather than a
claimed new native 49 measurement. The permanent public-CF regression
retains the 222 recognized roots from the tracked inputs. Typical
configuration paths, names, source text and raw layout records are not
part of the repository evidence. That increment validated required root framing only. The control-framing
follow-up below replaces its balanced-record-only child admission. Remaining
UI-property value semantics are separate work.

## Contained root-asset ownership and typed interface admission

The additional retained two-form case originally failed because a valid
root asset is owned by the Configuration properties/module-group UUID,
which differs from the Configuration UUID. Its `.8` role is HomePageWorkArea,
not CommandInterface (`.a`); it also carries ClientApplicationInterface `.b`.
A generated-input red regression reproduced the same owner failure on 27.
A second red regression reached the next missing interface-asset handler.

ConfigurationServiceFacts now exposes the checked module-group identity
from the existing root reader. Only that identity owns declared
Configuration assets; the configuration registry record retains its own
UUID. An unrelated configuration UUID, another descriptor UUID, nil or a
malformed group cannot authorize an asset. This does not alias all seven
contained sections or authorize an undeclared asset suffix.

Portable interface-asset readers now invert the existing adjacent typed
writers. They account for the full root, column/child counts, native node
kinds, UUIDs, visibility records, panel-definition payloads and terminators.
They reuse the existing work-area vocabulary and shared command visibility
model. Home-page entries require an admitted form descriptor/bundle.
CommandInterface and MainSectionCommandInterface reuse the existing complete
command-interface decoder through a plaintext entry. The measured legacy
visibility-only profile is admitted only with its exact three-empty-section
tail; both incomplete and additional tails are still rejected. All original stored
bytes remain unchanged; no unknown asset becomes an opaque success.
A native standard-tag panel with a nonstandard UUID remains representable,
and repeated definitions are preserved: the existing exporter already
measures such a standard-tag case and applies its own rendering policy.

The former fixed 100,000-command/visibility limit would have become a new
restriction on this admission path. It is replaced with bounds derived
from physically present fields, including checked override-pair arithmetic.
A 100,001-entry regression verifies both serialization and full decoding;
malformed huge declarations fail without allocating by the claimed count.
The existing shared native codec's resource limits are unchanged.

The retained reference input's SHA-256 is
`f2a236f7babbc194655e903e24f7686d25dc368ec6c4d0dd61af047b8db8b86a`,
identical to the already tracked public
`tests/fixtures/external/home_page/two_variable/input.cf`. Its preparation
receipt records native Windows **8.3.27.2214** create/import/apply. Reading
that database without changing it now reproduces **all sixteen SI bodies
byte for byte** with either selected portable profile. A permanent test
reads the same public CF directly and compares every generated SI SHA-256
against minimized native digests. This is one native 27 reference exercised
through both profiles, not an independent native85 measurement. The prior
native Windows85 default-button comparison remains a separate reference.

All six public stored home-page variants (including the 8.5 one-column
variant) pass the typed reader and model roundtrip. Further tests cover
nested client nodes, retained panel definitions, missing form references,
unknown revisions/nodes, invalid counts, invalid footer/tail state and
trailing bytes. No new native process, export tree or raw fixture was
created or committed for this increment.

## Acceptance still open

This portable metadata/service generator is not an executor or proof of
the complete apply cycle. Nested members and other metadata families,
real backend publication and application-startup checks remain work under
#817. They must be implemented and verified; promotion of Config rows
alone does not satisfy that acceptance.

## Complete control framing before publication

A separate failing regression preserved the tracked native default-button
fixture's complete envelope/root and each preceding control-class UUID,
while replacing its control record with `{999}`. Both `parse_complete` and
the bootstrap planner incorrectly succeeded before this change. That exact
computed-slot regression now fails admission. Additional tests cover known
control headers with malformed identity/name/discriminator/options, broken
embedded menu/tooltip payloads, malformed functional-options tuples, wrong
nested identity bindings and impossible child counts.

`FormControlFramingSchema` follows the existing native control writers and
the reader's measured short-revision normalization. It accounts for fixed
member roles, declared optional records, property bags and child counts,
including nested table columns, menus, bars, tooltips, search additions and
Gantt-owned tables. An iterative work list visits every declared control;
unknown records cannot disappear through the tolerant exporter's skip loop.
The class UUID is checked through the existing shared native vocabulary.
Anonymous auxiliary `{0}` identities remain valid in their declared typed
service roles; the public stored dynamic-list fixture is a counterexample
to universally requiring a two-member identity on auxiliaries. Functional
prefixes reuse the complete visibility/role model and checked role counts.

The source writer also has compact controls whose local item UUID occurs
both before the record and in its identity. Its exact paired writer grammar
is admitted only under the explicit source envelope and local-identity
binding. It is never a fallback for a failed native record. Positive tests
cover eleven compact control kinds, eight extended writer cases, nested
source controls, conditional tooltips and a group with 201 children. A
native envelope carrying compact source controls is a negative regression.
These are source-writer/admission checks, not a new platform-runtime
acceptance measurement for the compact source grammar.

The existing public-CF framing regression now checks the complete native
control graph as well. A read-only audit on the same 88 retained archives
and metadata-selected File form bundles checks all 759 previously counted
roots and their control graphs (755 root 50; four root 59). No 49 input is
newly claimed. The semantic control-kind vocabulary is reused by the
existing field-capability reader. The policy baseline adds only the five
reviewed diagnostic strings attached to typed schema results; every prior
baseline record remains unchanged.

This is complete control **framing/type** admission for the measured known
layouts, with typed property-bag revisions and existing readers. It does
not claim that every possible UI-property value, adoption/extension
semantic, backend transition or application-startup scenario is implemented.
No native process or new native export/raw fixture is needed for this
increment, and no stored form body is re-encoded by admission.

## Required root records before publication

The permanent native default-button regression preserves the complete
envelope, required prefix and control graph, and replaces the root event
collection with `{999}` at its computed schema slot. It was accepted by both
the complete reader and bootstrap planner before the fix. Events, command
sets and localized titles now use their complete shared typed grammars.
Checked counts bind each native event head to its tail and extra handlers;
the explicit source envelope selects its paired compact event grammar.

The same audit covers each required root property-bag key/value and trailer
member. Unknown keys, duplicate keys, mismatched serialized types, broken
references and impossible counts fail before publication. Known report
strings remain quoted serialized strings; this admission does not interpret
their application-specific contents. Report ValueLists reuse the SDK-owned class IDs and the data header with
`lastId=0`, whereas empty choice lists use a distinct `lastId=-1` profile.
Counted report-variant items follow the existing paired report-state writer:
class-bound item, quoted presentation, typed string value, complete picture
and exact reserved state. Unknown list/item profiles fail before publication.
Navigator groups use the existing revision-22 group framing, absent options
and a declared tooltip. Mobile command entries reuse the existing counted
content schema and typed item IDs.

Modern root conversion previously discarded twelve appended members before
admission. A separate permanent regression observed acceptance after
replacing an appended title with `{999}`. The original modern layout is now
checked first: localized title, picture (including its owned reference or
embedded payload), scalar members and the already typed generated panels.
Neither native nor compact source form bodies are rewritten by validation.

This increment checks required record framing and declared types. It does
not claim every UI-property semantic, unclassified report-list profile,
adoption transition or application-startup scenario.


The completed read-only required-record audit preserves the same 89 input
SHA-256 records: 88 archives plus the metadata-selected File input. All 538
declared File forms and all 759 recognized native roots pass (755 root 50,
four root 59). This includes 308 navigators and five populated report-variant
lists. No additional root 49 or platform runtime measurement is claimed.
The permanent regression suite also checks valid UUID picture references
without requiring an export-name lookup, and rejects malformed references.
All prior policy baseline records remain unchanged; the new helper adds
only the four reviewed diagnostic fingerprints.

## Navigator localized records

A fresh review preserved a valid native navigation group's complete framing
and replaced its Title with `{999}`. The permanent computed-slot regression
confirmed acceptance by the complete reader, native-layout validator and
bootstrap planner before the fix. TooltipTitle had the same gap: its role
was checked only as a braced record.

Both localized roles now come from `FormControlFramingSchema`, following the
paired native group writer's title and tooltip fields and their common
functional-prefix offset. They use the same complete localized-string
grammar as root and modern appended titles and WarningOnEdit. The tolerant
exporter reader remains unchanged. No storage bytes are normalized.

The regression checks each role under both native and explicit source
envelopes, with and without the prefix. Valid empty, single-language,
multilingual and escaped-quote records pass. Unknown records, compact empty
records in this native group role, missing members, malformed quoted strings
and overflowing declared counts fail. This is localized-record framing;
it adds no general UI-property semantic or platform-runtime claim.


The follow-up passes all 24 CommonForm regressions and the same 759 retained
native graphs, including 308 navigation groups. All 89 input SHA-256 hashes
remain unchanged. Affected package tests, all-target clippy, the physical
policy guard and strict OpenSpec pass. The baseline is unchanged.
