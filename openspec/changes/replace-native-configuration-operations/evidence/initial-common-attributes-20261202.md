# Initial ordinary common attributes, shared fields and indexes

Before this change, all six unused/automatic/indexed regression coordinates
failed with the unsupported CommonAttribute family. The failing-first
log SHA-256 is
`812EA49D0F148911CA75962C81D6207DA2B7033514B782017215D96E499AAD3F`.
The complete descriptor is verified through the existing closed compiler
graph. Initial traversal, not the incremental object-creation route, owns
shared physical fields. Allocate the field after the first applying owner's
own attributes, before its sections. Allocate an indexed document's
shared ByField identity once, after its members. Both documents use the
same identity, and the standard ByDocDate does not gain that shared key.

The existing use-map determines actual applicability. Ordinary common
fields and XDTO attributes use the same typed pattern as own fields, with
physical reference tables resolved after names allocation. A composite
with one distinct reference target stores a typed R part naming that
table, whereas multiple reference targets use the untyped R part.
Existing incremental guards are not relaxed. The shared platform base64
token writer also fixes the independent three-byte XDTO difference when
the encoded XML ends on a full 64-character line.

## Independent first-apply controls

All selected native configurations created, imported, applied and were
read back on 8.3.27.2214 and 8.5.1.1529. The read-only planner compares
all sixteen SI, complete DBSchema and DBNames, names publication, and
unchanged configuration promotion.

| Control | Exact admitted cases | Manifest SHA-256 |
| --- | ---: | --- |
| Unused, automatic, automatic additional-order index | 6 | `1658E51A689F66F1E65DF2BAD3B84D2AB09A40F351243541A4C17291B6148EAB` |
| All twelve Coverage property descriptors, explicit include/exclude, plain index | 8 | `16C186E885E908CC08D1BC879CD3D2F9450BB0C8C2CACEFFB7774D93D3D0053C` |
| Reference and composite types | 3 | `3FC020AB303374DFF5D4AB12CE149BFF7DEFBCF4733D19A95164CEC7D1C81275` |
| Fresh composite retry, multiple reference targets, ordinary owner's composite field | 6 | `C3D69FCD4937CF9A131C5261737B29EE542D5B4355FFEF53B409FCDAB85E800B` |

23 admitted controls, 368/368 SI, full names, publication and schema
equal. The original 27 composite snapshot carried a native malformed
versions count and remains an explicit refusal; the independent fresh
27 control of the same source shape succeeds without weakening the
versions check. The exact replay report hashes:

- `C9D51130E8C5FF9D855044A435EA0EC667EAED24CFD18281658E905044F3F4BA`
- `F41E35BAEFFE1126E65685A200939D8B615E9B7FA1BBB666202BDD4701697195`
- `83241A50F253E0AD8975B1C7F695A681B2347999BBBD90AA0C5A3E2239CFE6A0`
- `1FDD1D42C5CF3B5AFDFFFD2B8D44DA04B2B5079BCE40F7B84C4E912928B41AB6`

Four additional valid native data-separation controls (independent and
simultaneous, with correctly typed value/use session parameters on both
builds) are deliberately refused before publication. Independent-separator
controls add a native DataSeparationUse name, modify 22 existing physical
settings/history tables, and add a DataHistoryLatestVersions1 table;
simultaneous mode has its separate XDTO effect. Ordinary common field
generation cannot substitute for these system-schema changes. Manifest
`284D0BFD2FB71B7944BBF00E4ABC7C2282157E374693C647ACD2E96631387A53`;
refusal report
`0EEAFC0ABA4A6B21969105ED6D1ACB885FED349DE6218B883544C4B2F35A9169`.
Data-separation system-schema lifecycle and unrepresented owner families
are incomplete work, not admitted by row promotion.

Frozen production planner replay binary:
`82F638B077E91F00C81D0D3CDEB778B8D1F99BA03B068327B2219E5069192770`.
Four full public Coverage native-stage preflights (original/Russian
locale × 27/85) advance past all CommonAttribute descriptors to the
next first-application family, ExchangePlan. These remain preliminary
read-only admission checks; other owner/body effects are still open.

## Verification

- XDTO terminal-boundary failing-first log:
  `09E45F20108576517B60EF116438BE748A2DD61CC94A5B9D7CE922AF83ADD70E`.
- Single-reference composite failing-first log:
  `02E45F47B245699E8F8A1FCD14B4FDF9E1EEB376096614435E737097E2AA8660`
  (actual untyped mode 4, expected typed mode 3).
- Integrated component bootstrap: 96 passed, 0 failed; engine lib:
  182 passed, 0 failed, one historical ignored.
- Full `cargo test --locked -p ibcmd-restructure-engine`: 305 passed,
  0 failed, one historical ignored (including the common-form, form
  framing and root-asset integrations).
- Clippy warnings-denied, policy, strict OpenSpec passed.
- Full root CI and all backend/format/lifecycle acceptance remain required
  before the integrated draft can leave draft. No checks or baseline
  allowances were removed.
