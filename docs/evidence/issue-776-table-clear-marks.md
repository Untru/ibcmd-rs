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

## Independent donor and source-probe verification (2026-12-03)

The original raw records are immutable public synthetic witnesses at
fixture pin `6cee20df809b0deecd4db3ef8098e752e71078b8`. Extracting their
corresponding form rows from the current ordinary class seed after a fresh
native save yields lengths 10,147 and 10,314, not 10,234 and 10,762.
Those rows are not claimed to be byte-identical original donors.

To independently reproduce an exact native-saved donor, reverse only the
single ClearTableMarksAppearance UUID in each public record to the measured
allowed Refresh (2214) or DeselectAll (1529) UUID; overlay into the pinned
public seed, native load/apply, export and save. Extract the same .0 row
from the native-saved CF. It equals the reverse control byte-for-byte; the
native XML has the expected excluded Refresh/DeselectAll respectively.
Forward substitution of that single UUID reproduces the complete public
record. Independently overlay the unchanged public raw record and repeat
native load/apply/export/save; native save retains the exact raw record on
both builds while export omits the excluded command and matches the
published complete Form.xml.

| Build | Native-saved reverse donor row length / SHA-256 | Public raw row SHA-256 | Native Form.xml SHA-256 |
| --- | --- | --- | --- |
| 8.3.27.2214 | 10234 / `06b2e4ffdff24d053cbde626c519b9341e29cb3f416458418331c607df278bd3` | `25d365049e3680bc8226b669148e0e42b28261fce023cdfb5f1c6d7ece4956cb` | `497d2e3aafc6601da2587b9f0ba85da9c7a2567e10cc1910e273642935a15b21` |
| 8.5.1.1529 | 10762 / `3f993c75f36a2fecc0ae179765e4b785f2ac6eac65e02b7bc27467954acafd0c` | `bf554d1dd6657ddef6aead592a1db226c2f9c8853bef88c58dd485a59dc2d5ed` | `cbee32a1a4293cb11dafc6f156d44f284358954c82967bb36ef7d50d6a79ab5` |

The native-saved reverse-control CF SHA-256 was
`18b09b770456883ed52cc03d143fb7e143cbcdb7b4873961a147bee82b532e73`
(2214) and `cc01355ea5fc082193633f1967e895fbf370b6afdb641e0e42e4e7f423d7d362`
(1529). Exact binary hashes of the native writers are
`11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6d5a0cf732d02b`
and `4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20`.
The overlay/extractor is the existing assembler from commit
`8aac99687e610b32e84250baab159f80560d5b4e`; it does not provide expected XML.

The source-probe correction in 1c-fixtures#7 is already included in the
current fixture pin. An independent packed and unpacked comparison of
Catalog EditListForm row `05def75c-3bee-5b04-bddf-cb40b714237e.0`
between the original PR pin `a1b0e6b1` and `6cee20df` is exact:
2,281 packed bytes SHA-256
`275e3c9cfce22182189b25da5645607fe059dc16222bba4739625827f49155a3`;
10,094 unpacked bytes SHA-256
`02389009226be459e5ae05e519cb4a3ec6514ff5c99785febbe332a429512531`.
The original source-probe guards and the master 13-form comparison remain
unchanged. No new converter-owned baseline was substituted for native proof.
