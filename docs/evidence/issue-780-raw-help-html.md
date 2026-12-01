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
tags, and br is left as a void element. A known attachment can be addressed
through a local folder alias, while external links, unrelated folders,
plain text, comments and script content survive. Native Windows and macOS
emitted identical HTML bytes for the main raw case. The filesystem treatment
of the final dot in the attachment filename differs by host.

The implementation covers complete documents with explicit html/body and
supported layout. HTML recovery semantics for fragments, other doctypes and
unmeasured entity forms remain open under #780. The legacy raw witness stays
in the dedicated Coverage route because loading it via the platform's normal
XML writer can canonicalize the controlled physical input before export.
