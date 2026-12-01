# ClearTableMarksAppearance in table command exclusions

Windows 8.5.1.1529 preserves the excluded command on a table bound directly
to a DynamicList with `MainTable`. Native XML round trips held with
`DynamicDataRead` enabled or disabled, and with `SaveColors` set to `ForUser`,
`DontUse`, or absent. The positive `CovTableClearMarksWithMainTable` variant
entered the native-built class and combined corpora.

A direct DynamicList without `MainTable` rejects the same command in XML
on 8.5.1.1529. Windows 8.3.27.2214 rejects the command even with `MainTable`.
One UUID substitution in each native-generated form supplies the two
physical controls. Both platforms load and apply their respective patched
CF. Both native export rounds omit the command and retain the other form
properties. The 8.5 build also retains the physically stored command on CF
save, so a native export can prove its omission from a still-present row.

The two negative controls compare complete `Form.xml` bytes from the
public raw inputs. The previous reader exported the inapplicable command.
The positive control compares the complete form in the class and combined
corpora. The rule applies to the target XML profile and to a table whose
own binding selects the query-only DynamicList itself. Descendant bindings
retain the existing ownership behavior. Button command resolution still uses
the stored exclusions before the writer filters the XML command set.
