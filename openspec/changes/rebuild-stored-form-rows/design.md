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

The former retry accepted every writer error except a destination admission
failure. The following cases have distinct outcomes. They apply to SQL and
offline callers of the same staging function.

| Input or refusal | Handling | Evidence and exposure |
| --- | --- | --- |
| Module alone | Replace the quoted module field | Partial imports only. An empty XML file is an error. |
| Complete standalone match | Compare strict export before compiling, splice any supplied module | No sidecars, inherited bindings, preloaded transforms or non-default handler slots. |
| UUID storage reference without a resolver | Retry with an empty memory-only resolver | Single-object import. A bare identifier needs no metadata lookup. |
| Missing descriptor on a held tree | Preserve NotFound and use external bindings if supplied | Partial trees can omit role, type, style, picture, storage and other referenced files. An unreadable file is still an error. |
| Missing input with no binding | Keep the guarded stored writer with a warning | For instance, a table can retain the same unresolved role visibility. An unverified role edit must fail. |
| Missing implicit service controls | Keep the guarded stored writer with a warning | Partial and hand-written forms. New forms have a separate compact template path. |
| Legacy root or unavailable stored defaults | Keep the guarded stored writer only after the handler check | No legacy roots among 5,360 measured forms, all root 50. Partial root 59 is covered synthetically. |
| Stored admission failure, invalid declaration or path, unmeasured value or document, other compiler error | Surface the writer error | No range-based recovery for unidentified changes. |

The available full and partial platform imports measured row contents.
They did not count calls or refusals in this implementation. Per-class
incidence and the change in production acceptance remain unmeasured.
2.22, explicit or hidden handler slots and offline adoption already use
separate paths. The compact builder without a base cannot patch a stored row.
