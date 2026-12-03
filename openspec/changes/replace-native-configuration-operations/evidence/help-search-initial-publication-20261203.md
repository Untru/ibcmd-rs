# Initial HelpSearch publication from staged Help bodies

The bootstrap planner derives the master HelpSearch document, vocabulary and
postings streams from the staged owner Help assets. Each document binds the
registered asset row to its exact staged configuration version UUID. Indexed
HTML titles and literal token positions are extracted from the stored page;
documents with no page in a configured language retain the default-language
metadata synonym (or name) and empty positions. Attachments still undergo
complete framing validation without the neutral asset materialization quota.

The initial planner's document order, fallback labels, default-language
selection, positions, and wire framing were compared with independently
captured File database preimages and postimages. The read-only probe used
`plan_with_clock` with the native stage's real `CONFIGSAVE`, `PARAMS`, `FILES`
and `DBSCHEMA`; it did not copy postimage index streams into the planner input.
It compared all three inflated streams for every configured language, then
decoded both and separately compared IDs, titles, version fingerprints and
all literal positions. Both process configurations use the measured Russian
metadata-kind display labels on this host.

| Coverage revision | 8.3.27.2214 en_US/ru_RU | 8.5.1.1529 en_US/ru_RU |
| --- | --- | --- |
| Historical fixture `b914` | 4/4 indexes exact (1 document each) | 4/4 exact (3 documents each) |
| Pinned fixture `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00` | 4/4 exact (1 document each) | 4/4 exact (3 documents each) |

All 16 Coverage indexes (48 complete inflated streams) matched byte-for-byte.
The historical 27/85 receipt hashes are respectively
`8ce8e084ad8b27bf8fbd36bf391b2c854271ee0039f2b406c10ccedb944e64f4` and
`46d24bbd574ac209c77277e96ced3b4bee59354f1675f8b94d791a0a4a35c73f`;
current 27/85 respectively
`9ac23cbbc8432b9ddfe6c37b04e0be01fe28d2695ccd4397ecca3c5856dc3b8d` and
`2c3e3d6f7eec88402a24ee35e9d33aa4d30b7e8bc23cf1d23e2282b1021ceb41`.
The same receipt is produced for both database collations per fixture/profile.

The six independently generated grammar/title controls also admitted on both
platforms: all document counts, IDs, titles, version UUIDs and literal
positions matched, including missing-language pages. The German index matched
on both platforms. The English/Russian indexes differ by one and thirteen
additional native term/document pairs respectively in each control. The
native morphological and cross-script expansions still require an independent
implementation. These differences are retained as open acceptance under 6f;
the planner's report identifies the remaining linguistic behavior and
unclassified text-encoding routes. Incremental HelpSearch, other owner
families, process UI locales and actual three-backend publication are also
open. The read-only probe is not database runtime acceptance.

Probe source SHA-256:
`def34d15de30d6c7cde1743107258860b782a1764ab63a66bde2a8c7925cb722`.
Probe executable SHA-256:
`ed7bc334488cee739fc57bfc6a80e09f4c63574748c672a95fb6824d12322f78`.

## Unversioned Help assets after CF load

Two additional native generated-CF reference controls deliberately place a
Help body in the final undeclared archived version pair. On both target
profiles the native loader stages that body with the nil version UUID and
applies successfully. The three language indexes each contain nine of the
original ten documents. The nil-version owner is the only exclusion; on
8.3.27 it was previously document 1, and on 8.5.1 document 5. Surviving IDs
are contiguous 1–9 in their original relative order. The stored Help body
and HelpProps are still present. The aggregate native control receipt has
SHA-256 `6071f2ae1891b0d8867ec562dab827cc220508679954d64e78ce512b3a1ca3f7`.
The shared initial index constructor now omits only these nil fingerprints
before assigning IDs, including the empty-index case when all owners have
nil fingerprints. A failing-first test on both profiles previously refused
the entire application with `HelpSearch document version is nil` and now
checks the remaining document, contiguous ID and both stored assets.

## HTML lexical boundary correction

Independent review found ordinary HTML cases where XML lexical parsing
could lose body text after optional head termination or raw script/style,
or reject a literal ampersand. A dependency-free HTML tokenizer now handles
those measured regression shapes, including quoted attributes, RCDATA,
named/numeric references and inert nested content. The focused native-free
bootstrap test verifies the resulting HelpSearch index on both profiles.
All 14 frozen replay receipts remained identical to their original baseline;
the aggregate SHA-256 is `00cc0213c89c6fa832a5f759b008d35d8ec80e3bbd2139c72471f13872208ab4`.
Independent review approved the lexical fix after 8/8 lexical tests and the
bootstrap regression, with the explicit wider linguistic/encoding gaps
retained.

Verification:

- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap initial_populated_help_search_binds_owner_versions_and_literal_positions`
  failed before implementation with `native HelpSearch row absent` (test-only
  revision `bd4367f3c`), then passed on both synthetic profiles.
- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`:
  186 passed, zero failed.
- `cargo test --locked -p ibcmd-restructure-engine -p ibcmd-restructure -p ibcmd-compiler-families -p ibcmd-metadata-model --lib`:
  188 + 63 + 135 + 96 passed, zero failed, one existing ignored.
- `cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-restructure -p ibcmd-compiler-families -p ibcmd-metadata-model -p ibcmd-schema --all-targets -- -D warnings`:
  passed. Physical-adapter guard passed without a baseline change.
