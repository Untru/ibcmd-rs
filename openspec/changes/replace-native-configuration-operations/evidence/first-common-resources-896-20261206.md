# Common picture and scalar template first-publication checkpoint

Historical measured descriptor/body protocol is retained from `e03700050`,
`e719d0047`, `e0f235e6b` and the transparency correction in `f3a4794da`.
Existing typed descriptor writers provide exact AST verification; resource
registry entries use the same ordinary root traversal, and body bytes are
promoted unchanged. Unsupported body types remain explicit.

- `c535e4537` RED: complete plan refused `CommonPicture` on the measured
  compact mixed source; `f03cd2b66` GREEN: combined planner test on both
  profiles with physical members, static registry and Enumeration.
- Actual own File source import exposed the canonical picture sidecar and
  BOM/line-wrap difference. With canonical source and recovered decoder,
  `9fd211a18` passed create → XML import → staged export → apply → active
  export → own CF save → create/load/apply → export → repeat on both
  8.3.27.2214 and 8.5.1.1529; four compact File publications. All 16 SI
  payloads, DBNames, schema, original backup, exact source trees (excluding
  ConfigDumpInfo generation) and repeat bytes were checked by the test.
- `38a05fe24` RED: the native picture shape test refused `LoadTransparent`
  variants. The measured true/no-pixel and true/explicit-pixel shapes
  passed after the targeted codec correction. Invalid flags, reserved
  fields, mixed sentinel, false with a pixel and malformed stream remain
  refused.
- `6caa82be8` RED: all three source publication verifiers incorrectly
  inherited 200:1 standalone compatibility ratio, even on compact 2.4 MB
  valid source bodies. The subsequent Source-policy implementation verifies
  complete streams without that limit. Raw text is streamed; picture and
  binary template grammar uses schema-owned exact shallow shape, not a
  document byte quota. The picture verifier validates canonical padding
  bits without allocating decoded image content. The compatibility APIs
  retain their original bounded policy. The exact compiler-families suite
  passed 123/123 and its strict lib Clippy passed; policy guard passed.

The compact actual File and composed planner tests now include all three
picture transparency variants, invalid descriptors/suffixes and high-ratio
source bodies. On `771a440b6` the combined bootstrap suite passed 51/51 and
the cross-backend first-publication suite 8/8, but the actual File CLI test
was RED: normal XML staging still called the bounded scalar-template writer,
refusing 2.4 MB text and 1.8 MB binary input (both highly compressible).
`fbe516672` selected the explicit authored-source codec at the two scalar
stage call sites. A narrow codec test additionally exposed the empty binary
wrapper, addressed in `84ad6eee2` without admitting empty atoms in the
generic native parser. On that exact tree all three scalar Source codec
tests and the real cross-profile File test passed. It exercised the full
XML and CF create/import/apply/save/export cycle on both 8.3.27.2214 and
8.5.1.1529, including exact text, binary and zero-length binary exported
bytes, three picture transparency variants, all service rows and schema,
pre-apply backups and repeat no-op. The existing bounded scalar APIs still
refuse high-ratio bodies and empty binary atoms; no bypass flag was used.

Final full integrated gate is required. Live SQL acceptance,
non-scalar templates, owned templates, resource lifecycle after first
publication and all unmeasured shapes remain open.

No native ibcmd, Designer, EDT or real SQL was executed. Each File test used
its Drop-owned scratch and all four test roots were checked empty and removed.
The dedicated codec cycle copied only one 70-byte pinned public PNG per run;
each copy and exact own temp root were removed and absence checked. The
dedicated codec target was cleaned (712 files / 349,357,042 bytes), absent;
F free before/after 245,801,680,896 / 246,128,365,568 bytes. The existing
shared incremental build target is retained solely for the integrated
gate and imminent rerun, not duplicated or retained as evidence.

Integrated scratch roots were removed and absence checked after the failed
`771a440b6` and `fbe516672` cycles and successful `84ad6eee2` run. The latter
reported `TEST_EXIT=0 TMP_ABSENT=True`; F free before/after
254,322,896,896 / 254,322,495,488 bytes, C free before/after
30,507,646,976 / 30,595,596,288 bytes. Other independently owned builds were
running concurrently; the shared target is used for the next exact CI gate.
