# Complete raw Help HTML documents

The public case in [1c-fixtures#4](https://github.com/Untru/1c-fixtures/pull/4)
provides the input storage record and full Help XML, HTML, and attachment
oracles for Windows 8.3.27.2214 and 8.5.1.1529. The 1c-fixtures gitlink pins
the public fixture branch on top of the corpus already used by master.

The test `coverage_corpus::raw_help_html_document_matches_both_native_writers`
overlays the public raw input into the public configuration and checks all
three Help paths for both XML versions. It fails on the previous reader
because Help/ru.html lacks the BOM, doctype, and native element endings.
It passes with the document writer. The full `coverage_corpus::` suite
passes (55 tests), including the existing combined-tree baseline.

Additional native 8.3.27.2214 controls confirmed that the short HTML doctype
is preserved with canonical casing, img and meta are written with closing
tags, and br is left as a void element. A BOM and a supported doctype can
still precede an unnormalized body. The attribute probes distinguish a bare
boolean attribute from an explicit empty value and retain apostrophes inside
double-quoted values. The native writer decodes the measured numeric, NBSP
and alpha references while escaping reserved characters. A known attachment can be addressed
through a local folder alias, while external links, unrelated folders,
plain text, comments and script content survive. Native Windows and macOS
emitted identical HTML bytes for the main raw case. The filesystem treatment
of the final dot in the attachment filename differs by host.

When importing a supported Help page, the loader checks the stored page
against the same HTML renderer and compares the canonical export bytes.
HTML templates retain their existing reader and writer.

The physical-adapter baseline adds only the new HTML module. Its fingerprints
cover HTML syntax, element and attribute names. There are no configuration
object names or stored UUIDs in that addition.

The implementation covers complete documents with explicit html/body and
supported layout. HTML recovery semantics for fragments, other doctypes and
unmeasured entity forms remain open under #780. The legacy raw witness stays
in the dedicated Coverage route because loading it via the platform's normal
XML writer can canonicalize the controlled physical input before export.

## Independent Windows controls (2026-12-03)

On the current public seed, replace only the first page's base64 token in
`help-html-raw/input.record`, retaining the attachment and every other field.
Two distinct controls were overlaid, loaded/applied in disposable file
infobases and exported twice by each exact native build (2214 and 1529):

| Control | Raw input SHA-256 | Full native page SHA-256 |
| --- | --- | --- |
| Already canonical `native-ru.html` | `9016df1e670210653c8c34765860152f671a27dd88065d86b02425826ff0393c` | `88d0d5b0a4a3da08de991fee515a65f46f2194ddeecfc3094b8448c72c0970d4` |
| Synthetic uppercase title/textarea, literal `<BR/>` and `&amp;`, ordinary paragraph | `7cc7746752f9effd60cfaecba2303bffb683943d4b2d7d2ea9ff33ccff064d31` | `891184792958de094e8ac40ef0f25e1e8afe195b6990ee8039cc0fd02f22448b` |

Every native load/apply/export returned 0; both rounds matched on each
build; the Help.xml and attachment matched the original native oracles.
Unlike general-purpose HTML RCDATA semantics, the measured native writer
normalizes literal markup-looking `<BR/>` inside both title and textarea
to `<br>`. The complete 200-byte page, including BOM and doctype, is checked
by the expanded offline test. This is the platform's measured output, not
a claim about arbitrary HTML recovery or macOS attachment spelling.
