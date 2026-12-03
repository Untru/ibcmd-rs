# Configuration scalar information source/apply — 2026-12-03

## Native evidence and failing-first

The previously measured native `p6_config` and `p6b_kinds` probes and the
separate `Configuration Version` exclusive probe documented in
`docs/apply/restructuring-check.md` classify Version, Vendor and
UpdateCatalogAddress as harmless Configuration information, alongside the
five localized information properties. The measured full descriptor
reader/writer already use the same three scalar string coordinates; no new
layout or metadata-name special case is inferred here.

At test-only commit `102aace90`, `cargo test --locked -p ibcmd-compiler --lib configuration_scalar_information`
failed on Vendor (`prior vendor` instead of the new Unicode/escaped value),
and `cargo test --locked -p ibcmd-config-apply --lib configuration_scalar_information`
failed on the valid V67 scalar string pair. These are independent source
and admission failures.

The pre-scalar public debug candidate (built at `394cfbd62`, SHA-256
`b8e2c305fe2036d549b209fe62ba8425638a556ba3f2fbe2328457bec9a05974`,
no embedded commit) was exercised in disposable File test scratch with
empty PATH. On both exact profiles:

| Edit | Before correction |
| --- | --- |
| Version only | source import succeeds; own exclusive apply refuses `the conservative gate refuses descriptors, the restructuring check names no change in them` |
| Vendor only | source import refuses strict `Configuration.xml` readback |
| UpdateCatalogAddress only | same source refusal |

All six refusals kept the already prepared database byte-identical; no
native process or laboratory output was created.

## Component correction

Both tests pass after the correction. The exact schema-bound source patch
keeps every other property equal, preserves decoded quoted/Unicode/ampersand
content and clear/absent property semantics, and refuses a non-string raw
preimage, duplicate property or nested body. The exclusive component
accepts each individual valid scalar pair and the combined edit on V67,
V68, V76; invalid raw string types and unrelated coordinates are refused.
The previous localized/header and legacy Version paths remain intact.

All three display unit tests and both default-Role compiler tests passed.
Clippy `-D warnings` on compiler, config-apply, metadata-blob,
metadata-model and schema, physical-adapter guard (no baseline changes) and
strict OpenSpec passed.

## Public File publication

At `bced54c57`, the expanded permanent integration test
`file_infobase::own_file_configuration_localized_text_crosses_legacy_scalar_quota`
passed (1/1, 12.58s), exercising both exact profiles and the full previously
proved large localized-property lifecycle plus all three scalar properties
in the same existing-source update. Active rows and application data and
definitions remain unchanged while staging. After application the staged
root parts are promoted exactly, unrelated CONFIG, 16 SI payloads and other
data remain exact with a fresh ordinary service epoch, and the complete
canonical source tree is byte-identical excluding derived ConfigDumpInfo.
Repeat apply leaves the settled database byte-identical.

The integrated debug binary (SHA-256
`e0c744ad7f11a2cfe31444887f3ad39f0b143acada1bb1253d473cd937b7ab3e`,
no embedded commit) passed an additional six independent scalar changes
(one property per import/apply/export/repeat on 8.3.27.2214 and 8.5.1.1529).
Each full canonical XML tree matched exactly except ConfigDumpInfo, and
each repeat apply stayed byte-identical. Disposable test scratch was
removed automatically; no native tools or new lab caches were used.

The full combined local check, live SQL publication and independent native
existing-stage measurement remain separate verification steps.
