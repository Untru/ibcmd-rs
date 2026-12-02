# First application of CommonTemplate descriptors and retained MXL/DCS/AddIn

The failing-first bootstrap test
`initial_empty_spreadsheet_template_keeps_the_existing_mixed_configuration`
refused both profiles with "initial template body/service generation for
Some(\"SpreadsheetDocument\") is not implemented". Existing public Coverage
descriptors and packed native MXL/DCS bodies now exercise accepted promotion
and rejection of malformed envelopes/trailing compressed bytes. The
template-kind vocabulary and existing native MOXCEL reader are relocated
from the compiler coordinator to compiler-families, preserving the old
facade, writer and error semantics. One DCS frame parser owns all exact
document ranges; the planner also invokes the existing document-role
analyzer with StyleItem references from the configuration's verified graph.
The AddIn route reuses the existing binary-body reader.

## Independent native controls

Every selected case successfully creates, imports, applies and reads a
disposable native-file configuration on 8.3.27.2214 or 8.5.1.1529. Empty
and populated controls retain identical descriptor inventories. The
empty/body controls differ only in body rows; the common services do not
change when the body is filled. The read-only standalone planner replay
checks every SI, complete schema, DBNames, DBNamesVersion publication and
unchanged promoted Config.

| Control | Cases admitted | Exact SI rows | Native manifest SHA-256 |
| --- | ---: | ---: | --- |
| Nine added template descriptors with absent bodies | 2 | 32 | `764E79C0A5B7DAAA586C42E1965EF4B6DB53F60ED2A49D3C882F5B34A1DA13C1` |
| Same descriptors, real public MXL and DCS populated bodies | 2 | 32 | `1A709922AAA834755EE77471886FD3EEEC6CE61740BFAC3F32655BA51239FDA9` |
| Same descriptors, populated opaque AddIn binary template | 2 | 32 | `B1BC01459606B5D1DF5334A43EF223B19662F6353D4E0439A84F633AF90A763F` |

Frozen planner helper SHA-256
`E9CA98A8D33B3399F65B8616D688C21103D0EA4E6AF57AE3525C718A4B03CD6F`.
The four replay report hashes are:

- MXL/DCS: `D43229E9E04EA5489E2DF86949708F8D10538442DDA3CEB7F76F21974A67FD0B`;
- empty (27): `C51128B4886805B3BBFA93E58F1783306DA12BB926B7593529562E9A3087926D`;
- empty (85): `C289E7AE3688F4B91228108FE8B6FC93AA39E665646783A73EA2829019D255A8`;
- AddIn: `C107D43EF2A376DB58875387EF9DC6CDC6276B5710B5E21120A9F0187FC55913`.

All six admitted controls match all 96 SI rows as well as the complete
schema, names, publication and Config. No generated service relation is
added. The original paired populated GraphicalSchema controls (same
first manifest) are still refused before publication; their native bodies
are brace scheme records, not the XML body codec. These two valid native
controls are expressly **not** counted as admitted cases. Populated
AppearanceTemplate and HTMLDocument remain separate incomplete work.

The full Coverage read-only native-stage preflight (original and Russian
locales, both profiles) now reaches first-application schema/service
generation for CommonAttribute, instead of the descriptor gate for DCS/MXL.
This is **not** a complete body scan or apply of full Coverage.

## Local tests and policy

- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`:
  94 passed, 0 failed.
- `cargo test --locked -p ibcmd-compiler-families --lib`: 135 passed.
- `cargo test --locked -p ibcmd-restructure-engine --lib`: 181 passed,
  one historical ignored.
- `cargo test --locked -p ibcmd-compiler --lib compiler::bodies::`:
  103 passed; existing writer/reader compatibility tests retained.
- Focused Clippy with warnings denied, compiler/dump adapter check,
  format/policy and strict OpenSpec passed. The physical-adapter policy
  baseline relocates exactly the existing 4 MXL and 8 template-kind
  occurrences, drops the three removed resource literal matches and
  adds one empty file scope for DCS framing; no new literal allowance.

Full root CI and all backend/format/lifecycle acceptance remain for the
complete integrated draft; the existing required checks are unchanged.
