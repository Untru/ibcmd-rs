# Existing configuration: high-expansion TextDocument RED (2026-12-03)

The ordinary existing-base import differs from the base-free import: it
reconstructs the published rows as a CF, compiles selected edits against it,
repacks that image and verifies the result before staging. The base-free
Source policy alone does not reach these paths.

Measured sealed `91fd16f26ee1ae3080594686a7d80678d20982df`, dirty=false,
binary SHA-256 `c867a8b8d9d976c5cb7b86e634f2fc5774cd535f0589a6b801564275e99e213b`.
Script `probe-existing-text-template-source-policy-20261203.py`, SHA-256
`97801b2a5a2544953cb3f1426e1d02bacf3dd2e5a1b48769a4a386ba0491d130`.
Retained local receipt `existing-template-source-policy-91fd16f26-91846a41/manifest.json`,
SHA-256 `9fd7c6e5366b8a2e9276a622bf19d6c39265167a90a06eb2ad7130c4908cdb23`.
The clean-room template source is valid BOM-prefixed UTF-8, 2,430,003 bytes;
only the TextDocument body changes after a successful first publication.

| Exact platform | Create/import/apply small source | Existing XML import | Base unchanged |
|---|---|---|---|
| 8.3.27.2214 | 0/0/0 | Refused | Yes |
| 8.5.1.1529 | 0/0/0 | Refused | Yes |

Both failures originate from the generic staged body compiler's raw-DEFLATE
inverse applying the compatibility ratio quota to valid stored bytes
(491,520 decoded bytes / 2,377 packed bytes at refusal). No native runtime,
source-verification override, or quota increase was used. This is an actual
ordinary File route failure, not an existing-base SQL claim. B2.4 must also
prove an edit over a previously published highly compressible base.

## Subsequent public regression frontier

The tracked `file_infobase::existing_file_import_accepts_complete_high_expansion_text`
test failed before the Source adapter changes at the same 200:1 ratio
refusal (ordinary File import). After integrating checked row construction,
archive decode/repack, source compiler policy and packed-row readback at
`9acf0b0c5`, the test reached the *apply* command: exact staged template
bytes, late-malformed-source refusal and unchanged target/backup assertions
had passed. The newly observed refusal is:

```text
S1: unknown-step: CommonTemplate.CovTemplateType_TextDocument: Template:
staged body has invalid copy framing: copy body has no typed source-asset route
```

This is not a compression quota and cannot be fixed by weakening the
verification guard. Bind existing Template changes to the captured active
and effective metadata identities and complete native body codecs, then
rerun the entire public lifecycle on both profiles including the second
large-base edit. Live SQL evidence remains separate.

## Integrated public File GREEN

At `367961e83`, the full `file_infobase::existing_file_import_accepts_complete_high_expansion_text`
test passes. Both runtime profiles first create/import/apply a tiny template,
then perform two independent 2,430,003-byte TextDocument edits (including an
edit over a previously high-expansion published base). After each stage, a
malformed late descriptor refuses with target and backup unchanged. Each
apply promotes the complete exact template raw body, empties CONFIGSAVE,
exports the exact expected text bytes and repeats as a byte no-op. The
module-only retained-body test passes in the same command: **2 tests, 0
failures**, covering both platform profiles in each. There is no native tool
in candidate PATH; this is an actual own File cycle and not a live SQL claim.

Shared typed admission proof and SQL exact selected preimage tests:
[existing Template copy admission](existing-template-copy-admission-20261203.md).
