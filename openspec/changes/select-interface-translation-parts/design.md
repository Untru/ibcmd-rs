# Design

Use two parts. `captions` means localized metadata, managed forms, and
supported resources. `nstr` means supported BSL `NStr` calls. A target absent
from the part map uses both parts. Normalize language codes for matching and
reject duplicate, empty, unknown, or mode-incompatible settings.

The existing `[[translation]]` file format gains `interface-parts`, a map
from a listed target to its parts. The CLI resolves a saved profile with
`--translation-profile`. Inline invocations can repeat
`--interface-parts LANG=PART[,PART]`. Saved profiles accept optional
`--target-language` filters and share their remaining input settings with
VS Code and MCP.

Filter the layout inventory, diagnostics, and applied writes by the same
effective target selection. Preview communicates that selection explicitly.
Language registration is validated for each active target. A strict refusal
precedes publication.

Model conversion continues to take a separate RU→EN profile. To produce an
artifact with both operations, apply interface dictionaries to the original
logical addresses first, then use the translated tree as the input for model
conversion and archive compilation. Model conversion preserves localized
values while it renames identifiers.

Keep parameter comparison in the existing command reference and its linked
parameter index. Classify by command and compare the native-compatible
surface against built-in platform help.
