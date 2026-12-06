# Native HelpSearch master-index wire format

Six newly generated small File controls (ten help-owning catalogs on each
profile; then three owners with title/fallback language variants on each
profile) were created/imported/applied by the two native builds. All input
documents are generated from public fixtures; full databases and raw pages
stay outside Git. The title controls have only 12 published configuration
rows, confirming that a help body itself triggers rebuilding. The grammar
controls include explicit HTML titles and markup, one absent/empty page,
repeated words (140 occurrences), punctuation, Unicode, and en/ru/de pages.

Immutable native manifests SHA-256:

| Profile | Grammar controls | Russian default / English default |
| --- | --- | --- |
| 8.3.27.2214 | `d37f7737ed5708ebc5e317bf5e4c2486fe20dbf7e30688a94d298b333cdd7e68` | `f7af28481732da953522be1ca221a8e39bbd844304299fadb12a85b8fffe22b3`, `c73352b0844652ca887e7328812440f789f2bb893641b849874a8f10cac33f88` |
| 8.5.1.1529 | `539407b3e466839552aabcc6bf6938d4af216415f9d14890bdba8bad913652e1` | `05799e6282d52e9cb5dae015fa2a0bdd02213b6df66a4de9b0db399aad0df665`, `b8ee716db89931e27fe68f79ca3ea1c60409303a72f344cebffd3b6542f4b2c8` |

Independent analysis (semantic receipt SHA-256 `ea13f40d088137a408f5d8049becff70d57816402b85bfcbab9a14a70a3349a4`)
reproduces the structural hypotheses from the earlier saved wave3 survey:

- Docs fields: ordered positive document ID, maximum term occurrence count,
  staged version UUID in little-endian byte order followed by four zero
  bytes, native URL, title. Every language includes every help-owning
  document; missing language pages have no postings and frequency zero.
- Vocabulary: ordinal terms and consecutive byte ranges partition the
  entire postings stream. Terms store byte lengths and offsets.
- Postings: absolute ordered document ID and position-stream **byte
  length**, both big-endian seven-bit varints with a high-bit terminator;
  positions are delta-coded within that document. All values fit the
  measured u32 representation, including multibyte examples.
- Titles: an explicit HTML title is indexed first; the user-visible title
  retains whitespace except line-break normalization. The fallback uses
  the configuration's default-language synonym (or object name), with
  the native localized object-kind prefix. The measured process uses
  Russian prefixes for both database collations and both ScriptVariants.
- Lexical behavior: literal lowercased text tokens and additional native
  morphological forms occur at the same positions; e.g. native expands
  `running`, `runs`, `ran` to `run` as well as retaining the literal
  terms. Russian and cross-script word-form variants also occur. This
  linguistic expansion is separate from the wire format; it is not
  established by a successful structural re-encode.

The portable reader/writer validates complete UTF-16LE records, character
boundaries, canonical integers, partition, ordering, duplicate identities,
version framing, position arithmetic and measured max-frequency semantics.
Four permanent focused tests passed after the explicit missing-codec RED,
all 63 restructure library tests and Clippy passed. A standalone exact
linked reader/writer (SHA-256
`608e17c9a83f8a68f1cbf5faa456898817928c163a24dcb137a28398040e956e`)
decoded and independently re-encoded all three **inflated** streams:
22 populated/language-specific indexes (six new controls plus four full
Coverage snapshots), and 174 empty indexes in the prior 214 frozen
controls. All 196 were identical. This proves a storage format, not
generation of native linguistic terms, actual search, or publication into
all six backends/profiles. Those acceptance requirements remain open.
