# Complete raw Help HTML documents

The public case in [1c-fixtures#4](https://github.com/Untru/1c-fixtures/pull/4)
provides the input storage record and full Help XML, HTML, and attachment
oracles for Windows 8.3.27.2214 and 8.5.1.1529. The 1c-fixtures gitlink uses
the same reviewed seven-file change on top of the prior consumer pin so it
does not also pick up unrelated corpus updates.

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
