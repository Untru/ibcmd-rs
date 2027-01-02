# Design

The packed row is authoritative. A container supplies context and does not
replace the input row. Use the same form writer and read-back checks as CF
overlay. Explicit platform selection fixes the XML dialect. A standalone
row cannot establish the mapping between an arbitrary metadata name and a
UUID. Require the container when the mapping is needed. Inferring bindings
by position could silently redirect a reference.

SQL staging also receives partial trees. A missing file can allow resolution
from an external declaration. A damaged file or a path outside the held
tree cannot. Keep compatibility for inputs that the native writer cannot
yet replace safely. Module-only changes need just the stored module span.

## Stored import refusal inventory

For an ordinary stored form the former retry attempted a range edit after
any writer error except a destination admission failure. The cases below
apply to SQL and offline callers of the same staging function.

| Input or refusal | Handling | Evidence and exposure |
| --- | --- | --- |
| Module alone | Replace the quoted module field | Partial imports only. An empty XML file is an error. |
| Complete standalone match | Compare strict export before compiling, splice any supplied module | No sidecars, inherited bindings, preloaded transforms or non-default handler slots. |
| UUID storage reference without a resolver | Retry with a memory-only resolver containing just this form’s item files | Single-object import. A bare identifier needs no metadata lookup. |
| Missing descriptor on a held tree | Preserve NotFound and use external bindings if supplied | Partial trees can omit role, type, style, picture, storage and other referenced files. An unreadable file is still an error. |
| Missing input with no binding | Keep the guarded stored writer with a warning | For instance, a table can retain the same unresolved role visibility. The stored writer refuses a role edit it cannot bind. Readback can expose ignored changes within the limits below. |
| Missing implicit service controls | Keep the guarded stored writer with a warning | Partial and hand-written forms. New forms have a separate compact template path. |
| Legacy root or unavailable stored defaults | Keep the guarded stored writer only after the handler check | No legacy roots among 5,360 measured forms, all root 50. A partial root 59 without its trailer now fails strict export. |
| Stored admission failure, invalid declaration or path, unmeasured value or document, other compiler error | Surface the writer error | Nine forms still bound removed attributes in the partial-import case in docs/import/override.md section 3.2. Both writers refused them. |

The available full and partial platform imports measured row contents.
They did not count calls or refusals in this implementation. Per-class
incidence and the change in production acceptance remain unmeasured.
2.22, explicit or hidden handler slots and offline adoption already use
separate paths. The compact builder without a base cannot patch a stored row.

The rights writer records 7,239 UserVisible blocks and 376 command Use
blocks in its corpus. The settings writer records three cases of forms as
storage. The frequencies of missing roles and unresolved UUIDs are unknown.

## Static audit of unmeasured values

Compared a20dab8ee (before the restriction), f5226513b and the import
at 7541e3978. All three have **184 matching source lines** under
`crates/ibcmd-form-writer/src`. Count each line with a double quote and
a case-insensitive match for
`unmeasured|not measured|no measured|no 8\.5 code|cannot place|unplaceable`,
excluding lines starting with `//` after trimming and stopping each file
at `mod tests {`. The ranges below refer to d131cc1cb. A helper can have
many callers. Other wording, including "unsupported", falls outside this
count. These are static diagnostics. Runtime refusal counts are unknown.

For 2.20, a parse error in the former readiness check stopped the import.
A nonempty blocker list still allowed a stored edit. For 2.21 a projection
failure could itself become a blocker and leave the original XML for the
stored reader. "Edit attempted" below means **possible pass to refusal**
whenever the stored reader and range writer accepted the input, including
when they ignored the change. Shared validation failures stayed refusals.
The new column applies when this is the first writer error. The same
restriction on unmeasured values already applied at f5226513b.

| Source and class | Lines | Before | Now |
| --- | ---: | --- | --- |
| lib.rs 1–700, measured slots and item templates | 6 | Edit attempted for writer-only checks | Refuse |
| 701–3300, paths, UseAlways, saved data and mobile settings | 7 | Edit attempted after parsing, unresolved required patch bindings failed | Refuse unknown paths and values |
| 3301–3940, common item properties, shortcuts, commands, rights and services | 11 | Edit attempted, retained controls could keep old settings | Refuse unknown values, missing services remain eligible |
| 3941–4400 and 5177–5727, table records, enums, additions and events | 17 | Edit attempted subject to stored table checks | Refuse |
| 4401–5176, root classes and property bags | 4 | Edit attempted unless destination admission failed | Refuse |
| 5728–5949, groups, pages, popups and colours | 17 | Edit attempted, unsupported group styles could stay unchanged | Refuse |
| 5950–6646, command targets, fonts, choices, parameters and shortcuts | 9 | Edit attempted after parsing, strict unresolved references failed | Refuse unknown values |
| 6647–7316, field kinds, enums, periods and events | 15 | Edit attempted for writer-only checks | Refuse |
| 7317–7866, decorations, borders, pictures, colours, events and tooltips | 14 | Edit attempted, retained items could keep old appearance | Refuse unknown values |
| 7867–9050, link paths and typed values | 3 | Edit attempted after parsing | Refuse |
| 9051–10000, root, bar and command values and associations | 9 | Passed for ignored bar DisplayImportance and command Shortcut on an otherwise writable row | Refuse, see unmeasured_values_that_the_stored_writer_skips_refuse_the_import |
| 10001–10340, missing service helper | 1 | Edit attempted | Edit attempted with readback |
| 10341–11380, strict PeriodField and unmapped properties | 17 | Shared parser refusals blocked both, writer-only checks allowed an edit attempt | Refuse |
| 11381–17860, interface, group and metadata command references | 6 | Shared parse errors refused, otherwise edit attempted | Refuse unknown values |
| 17861–28581, stored edit restrictions including Delete and CurrentRowUse | 3 | Refused by range writer | Still refused if reached |
| form/load_8_5_1.rs, projected enums, colours, document fields and table modes | 5 | Projection blocker could allow edit attempt | Refuse unknown values |
| dynamic_list.rs, DCS styles, types, tables, keys and structure | 9 | Edit attempted subject to stored DCS checks | Refuse |
| form_chart.rs, charts, Gantt, gauges, data, labels, palette and styles | 23 | Edit attempted after parsing | Refuse |
| form_planner.rs, planner dimensions, scale labels, lines and borders | 8 | Edit attempted after parsing | Refuse |

Further acceptance boundaries outside the diagnostic count:

- A present but empty Form.xml could pass as a module edit. It now fails.
  An absent Form.xml still allows the module edit.
- A missing style, owner or 8.5 picture could pass before f5226513b and
  failed there. A typed missing input now permits an edit again. An
  unreadable or malformed descriptor, invalid member, unsupported document
  or missing declaration could pass if ignored by the former edit. Each
  now fails when it causes the native refusal. A failed item file read
  during the no-tree retry also fails the import.
- An earlier missing input can hide later invalid values. With verification
  off, an edit can therefore leave damage that prevents export. For example,
  the single-row comparison warns about a short root 59 without its trailer.
- Missing rows, destination admission, 2.22, non-default handlers and the
  offline adopted-form adapter do not gain a new range fallback.

## Stored edits and verification

The native writer preserves a missing file through constant, register
record set, composite owner, defined type, chart style and command group
lookups. Chart colours first use the configuration style. Only an absent
style allows a platform colour of the same name to take its place. A
successful alternative supplies the owner. Only a search in which every
candidate returned NotFound qualifies as a missing file. An unknown member
of a found owner, a malformed file or an unclassified failure cannot by
itself authorize a stored edit.

Verified SQL and file loads record each compatibility form and the reason
for the edit. They defer comparison to the complete export with names.
An export failure stops the load. SQL compares XML after
handler projection and normalization of native defaults such as an
automatic button background. Line endings are made equal. Stored lists are
compared in order, single properties of an element by name, and duplicates
are counted. Swapping controls with different tags still changes the layout.
Only a mismatch triggers a detailed comparison of the normalized request.
The refusal includes the missing input and every remaining difference for
that form. If the export itself fails, it includes the recorded reasons.
The first 25 files in SQL and the first 20 paths in file load are listed
as usual. Only compatibility forms are also listed beyond those limits.
A selected file import with changed objects and no Configuration.xml
requires verification even with --no-verify or IBCMD_RS_STAGE_VERIFY=0.

Without verification, SQL and file loads read the edited row once with
empty name indexes. The reader uses the requested XML profile and adoption
facts, including an embedded BaseForm when present. The 2.21 profile keeps
the table events OnHover and OnSelectedRowsSetChange by name.

- A successful read lists all comparable differences in the warning.
  A symbolic reference facing a physical identifier or numeric binding
  path cannot establish a loss. The diagnostic counts such references
  under "not checked, no names". It compares explicit identifiers,
  literal properties, missing elements and changes in group size. It
  compares the count of enabled roles without inferring a mapping between
  named roles or types and UUIDs. An omitted custom font can still appear
  as a loss because the XML alone cannot establish why it is absent.
- Once the guarded edit succeeds, any failure to export or compare that
  row produces "could not compare: <reason>" and the load continues.
  This includes malformed references and opaque records. A failed edit
  itself still stops the load with both the edit and native writer errors.

A fresh table without handlers can omit the empty picture path. Rebuilding
over a stored row can add `{"S",""}` in that position. This difference in
stored defaults is invisible in Form.xml.

## SQL adopted forms

For XML 2.20 the main form supplies declarations through the descriptor's
ExtendedConfigurationObject. The SQL writer compiles both the local layout
and the supplied BaseForm. A sparse control can bind to an attribute
declared only in the main form. The SQL prefetch test covers two stored
rows with the same binding and no explicit interceptors.

- With an embedded snapshot, the writer emits eleven envelope members.
  FormBodyEnvelopeSchema accepts seven or ten. Both revisions therefore
  require native compilation at the implicit handler check. Missing main
  declarations fail there, even for unchanged sparse XML.
- Without the snapshot, the ten-member row passes the handler check.
  At a20dab8ee a missing declaration could pass through the range writer,
  retaining the binding but omitting a requested BaseForm. This is a
  pass to refusal when the native writer cannot resolve the path.
- With main declarations available, either row can acquire the changed
  BaseForm without changing the local binding. XML 2.21 and 2.22 use
  local bindings and are outside this 2.20 test.

## Remaining range writes

- SQL staging and callers using the same import function can still attempt
  the compatibility cases above. A failed attempt reports both causes.
- Compact construction fills a fresh template. The separate 2.22 route
  allows compact replay with a stored row only on exact byte equality.
- Offline adoption handles inherited snapshots separately. Neither row
  overlay nor active-source export calls the stored range writer.
