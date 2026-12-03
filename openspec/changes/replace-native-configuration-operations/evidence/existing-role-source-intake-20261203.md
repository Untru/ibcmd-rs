# Role source intake: measured dependent field denial

## Reproduction and native observation

The exact sealed candidate `91fd16f26ee1ae3080594686a7d80678d20982df`
(binary SHA-256 `c867a8b8d9d976c5cb7b86e634f2fc5774cd535f0589a6b801564275e99e213b`)
exported each frozen old, native-created File configuration and imported the
single edited Rights.xml from its paired restriction control. Both platforms
refused before publication at CF read-back verification. Immutable receipt
SHA-256 `15f8423ba88c53ebef0d1a2902e12b99a086307c68bc3468da5e27b59c7458f2`.

The source is a generated noncanonical document, not the output of a native
export. Comparing the existing source writer's 674-byte plaintext against
the independently native imported/applied 754-byte Rights row gives precisely
two missing right pairs, one for a declared direct Catalog attribute and
one for a Catalog standard attribute. Each native pair includes the explicit
unrestricted `View=false` followed by the implicit `Edit=false`. All other
plaintext bytes, including the two field restrictions, reference identity,
object iteration order, restriction template and flags, already match.
The controls have `setForNewObjects=false`, `setForAttributesByDefault=true`
and `independentRightsOfChildObjects=false`.

The old sealed **own** exporter was also run read-only on exact copies of
the two frozen native new applied infobases; the input file hashes were
unchanged. It prints both false rights, canonical structural indentation
and the already measured physical-UUID XML object order. This projection
is not a fresh native export. The raw native rows are the independent
intake oracle; canonical own export is a separate read-back witness.

## Fix and scope

`e5afef587ffe6a14b20f8eb916548e8614a9ef56` applies a narrow schema-owned
default on an own direct Catalog Attribute or StandardAttribute only, in
the measured main configuration/flag cohort and for a sole unrestricted
explicit View denial. Existing explicit rights, adopted targets, source
extension markers, other field categories, flag combinations and restricted
rights are not normalized. No change is made to the native object order
algorithm or restriction/condition values.

The writer and its typed read-back share this projection; the existing
outer compiled-load verification compares the complete Role document at
the exact `Roles/<owner>/Ext/Rights.xml` route. The comparator permits
structural layout and physical XML object ordering differences only in the
known native envelope, and the one measured dependent right expansion.
Other explicit rights, conditions (including scalar newline and spaces),
restriction order, templates and flags remain equal. Unknown attributes,
foreign namespaces, mismatched dialect and document-level comments/PI/DTD
cannot vanish in the comparison. Other source routes retain their existing
read-back policies.

## Evidence

| Profile | Old writer plaintext SHA-256 | Fixed writer/native plaintext SHA-256 | Canonical own export of native raw SHA-256 |
| --- | --- | --- | --- |
| 8.3.27.2214 | `080d4e875276ccac8c02fc466d0cd511630814e2b7de7781b0e26db2d8a14568` | `da58a059b0f3c53e4e2115c527b2c85c512b1d5c7014d11121b0552eedb8d60c` | `cb13fb61e056bb03b95623c7a8d4ad06bd1d8a6e90e435e3813772da1a8ca652` |
| 8.5.1.1529 | `4acc1ddcc6e50c928bdbd1a30744606768585a64ebfeea2c438fe7e3493d5032` | `6dad8c081f5fc598a4a1f71a2f6d3deaae55a7d4e83296fdf0410b2660a80bfb` | `216f9bf6e9b239300c603913bfd5618b45f509bd65222c85646f386f530827af` |

Permanent regression before the fix failed with zero instead of two
native dependent denials. Red log SHA-256
`FC3F096569CDF0D453A195C1505F01E0C61F2CE090C553420AD7F97526E46D5A`.
After the fix:

- `cargo test --locked -p ibcmd-metadata-blob --lib role_rights_writer::tests`:
  5/5, including exact generated native pair, measured semantic read-back,
  changed condition/explicit right/namespace/attribute/dialect refusal and
  main-versus-extension marker checks; log
  `ED415A095D106CCD636332315EDBF4B66EB0916DA5FA9D3C7A770522A6C56DD8`.
- `cargo run --locked -p ibcmd-metadata-blob --example role_rights_source_receipt`
  with the generated source and the canonical projection of the corresponding
  native raw body: native plaintext exact **2/2**, strict typed read-back
  **2/2**, logs `F0534480E99528F1BBD3D952925ADCCB817F0E3D690ACA121DC4B77EE875F8C6`
  and `430CE367CA5951FFF93FF0776F0BC4FAF0E2420400B12ACA8B116FE405C1DF76`.
- `cargo clippy --locked -p ibcmd-metadata-blob -p ibcmd-schema --all-targets -- -D warnings`:
  passed, log `115B30F942B055E3A500C17A2D11ABA5688546C431FFD182BBDEA526F76AE8AF`.
- Physical-adapter policy passed with unchanged baseline.

The subsequent exact integrated CLI import/apply/export must still be
measured. Compare the original generated source via the typed intake rule,
not by equating its noncanonical text with exported XML. Compare the new
export bytewise against the canonical projection of the independent native
stored row. Re-import of an already canonical export has a different
insertion sequence for the native unordered object table and is not the
same raw-order control. This evidence does not claim a native existing
generation or Role addition/removal oracle.
