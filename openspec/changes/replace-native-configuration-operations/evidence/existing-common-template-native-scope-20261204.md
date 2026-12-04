# Existing CommonTemplate lifecycle — frozen oracle scope

Independent exact-runtime initial controls already exist for the same
Configuration with three empty CommonTemplate declarations and then
three corresponding template payloads. The immutable
`initial-templates-extended-64befd67c9/manifest.json` has SHA-256
`764e79c0a5b7daaa586c42e1965ef4b6db53f60ed2a49d3c882f5b34a1da13c1`.

The only authored source changes in both pairs are:

- `CommonTemplates/CovEnglishComposition/Ext/Template.xml` (DCS)
- `CommonTemplates/CovGraphicalSchemaBody/Ext/Template.xml` (graphical)
- `CommonTemplates/CovMxlFontValue06/Ext/Template.xml` (spreadsheet)

| Runtime | Source state | Applied File SHA-256 | Applied rows SHA-256 |
|---|---|---|---|
| 8.3.27.2214 | Empty bodies | `767fd35229cc9b53d30da836a26a7198ffce083456463f3252a96879bd552f02` | `d49e83d8af15934cf55f6a14f449285794dbc623acf4ac80cd7a31acf3e4402a` |
| 8.3.27.2214 | Present bodies | `121d77444876a4a4ac6e6f7b00e46c340eb0f874494044a5509c20260cd5561d` | `b62e767a0eb08a8099c8c1785ccff84a573a8da593ef363dad181d3fd951dd41` |
| 8.5.1.1529 | Empty bodies | `f78e0aebca18fb14563ba1d16ff29c3f5338fbdb37b305b5fd477066f5414996` | `85ab28433bb76aab22dc407e3698039dea4afe2829a566ecb412ccf387e60f66` |
| 8.5.1.1529 | Present bodies | `14f66291458c9228db06ef04201e64d521ca03e1dc60247834085b0cfe708d95` | `dc35464b05d78b8e58fa56965dc601f70e3201b7016c597448adf927fe9eedb4` |

Read-only comparison:

- Each pair adds exactly three Config body rows, with no removals
  (51 to 54 logical rows). Four existing streams differ: the
  Configuration descriptor's generated footer, two independently
  generated CommonModule bodies, and the versions stream. Those
  differences are not evidence of an existing transition changing
  unrelated metadata.
- All 17 SI/DBNames payloads are exactly equal, including registry.
- All 71 non-service table data and logical definitions are equal.
  Five tables have different physical page allocation pointers in the
  independently created images. The complete definitions include those
  pointers; they are not byte-identical physical snapshots. This
  distinction is confined to comparison, not a product normalization.

There are also independently generated mixed resource membership
controls under `bootstrap/common-resources-4297a47a81`.
The lifecycle control manifest SHA-256 is
`bf435fefcd91d6a1292836cbf79e3e830a445ae749fab18b9dd6aaf4c19e104f`.
For the same source with/without CommonPicture and CommonTemplate,
16/17 SI/DBNames payloads agree; the only changed service is registry.
All non-service logical definitions and row data agree.
The 27 reference is 8.3.27.2214; the historical 85 reference is
8.5.1.1150, not an exact 1529 membership proof.

## Next implementation and acceptance

The ordinary existing retained-body path is not an owner/body lifecycle
proof. Use the existing strict resource codec and complete descriptor
graph in the root registry projection to bind optional bodies, owner
membership, type and versions together. Prove the new body against the
declared effective owner before allowing an addition. Prove removal
against the active inventory and exact deleted protocol, and preserve
unrelated service/schema/data. Use tiny generated public fixture tests
for all three body codecs, first/last CommonTemplate and reversals,
then replay the frozen exact-runtime pairs without platform tools.
Keep unsupported template payload codecs fail-closed until implemented.

## Failing-first implementation and intermediate proofs

The permanent File test
`file_infobase::existing_file_common_template_optional_body_cycle_on_both_exact_profiles`
initially refused the three added source bodies during the existing XML
import's exact readback (DCS and MXL). Isolating the graphical body first
gave the separate apply RED: `changed existing template has no active body
[body-row-unreadable]`. After allowing validation of a new typed body,
the legacy source adapter's raw XML fallback was exposed:
`expected '{' at byte 0`. Native graphical templates are not raw XML.
The independent native projection also initially refused the actual
body row as an unrelated stored-row change.

For a newly present CommonTemplate body, the offline source compiler
now selects the existing base-free typed writer only after reconstructing
the complete old owner descriptor AST. Existing physical bodies keep
their retained adapter. The exact import readback uses the already
measured DCS script-variant canonical spelling, bound to the same source
and exported Configuration context; it does not accept a changed value
or an unrelated XML file. The body-only root registry transition now
validates the full typed old and new resource graph. The selected
retained SQL reader cannot admit a newly present body independently of
that complete proof.

Verification:

- File CLI regression: 7 directed import/apply/export/repeat stages per
  exact profile, all passed without native discovery. GraphicalSchema,
  DCS and MXL bodies, empty body membership, removal/restoration,
  first/last template class and exact canonical source readback.
- `role_registry_first_pair --closed-common-template-retained <profile>
  <templates-empty> <templates-body>`: both exact profiles passed.
  Three retained modifications and entire registry equality in both
  directions. Unrelated independently compiled module rows remain
  associated with their own preimage.
- `common_template_lifecycle_binds_sql_and_shared_postgres_publication`:
  six directed plans per profile. Both SQL planner proofs match,
  reject physical part digest drift, preserve the unrelated Catalog
  descriptor and its schema, and publish/remove the exact versioned rows.
- Newly present malformed TextDocument body refusal and selected-retained
  reader absence refusal pass. The root DCS verification regression
  also rejects an altered output parameter value or wrong file path.
- Full config-apply library: 352 passed; full engine library: 200 passed,
  bootstrap: 204 passed, along with enabled integration suites. All
  existing opt-in native/live tests remain opt-in. Clippy for both
  crates, physical-adapter policy with no baseline change and strict
  OpenSpec passed.

The initial synthetic SQL fixture also exposed the separate existing
first-bootstrap refusal for a Catalog-owned Template (`ConfigSave holds
unlisted descriptor`). The CommonTemplate planner test isolates the
root feature with a retained Catalog without that unsupported child.
The known owned-Template publication gap is not considered resolved.

## Sealed actual File cycles on the frozen native bases

The `iter` binary of clean commit
`8130384f5201b7e1d6c8db236a57c79bc3b25236` (embedded commit,
dirty=false) has SHA-256
`193e18d3a89ba75a4882a2809d8235a1d585b92f5be7d376ddbbcc610cfcaab9`.
Independent physical reader:
`6dc650469084c10f7506d4aed6373df6be35fc36f8c11096ffd225cb31edd07b`.
The `tools/replay-existing-registry-leaves.py --matrix templates
--controls <immutable controls> --execute` driver validates both
digests, works on one approximately four MB disposable database at
a time on F with no platform discovery, and revalidates the frozen
preimages after each case.

Receipt `own-templates-registry-matrix-cfceacac53e54d66adf95903138d7124/manifest.json`,
SHA-256 `6d2913ea5711c21fd0d7cd863bf918cf275f2612530659160a884a3a458c4446`.
All **4/4 strict** cases and **48/48 commands** passed: add the three
bodies, remove them, reverse the transition and repeat apply on each
exact runtime. All canonical source files, non-service schema/data,
complete compressed registry in both directions, empty staging and
no-write repeat passed. The only explicit authored-to-canonical
projection was the known DCS parameter spelling of the Russian 27
configuration in the add case. The input was not rewritten. The
English 1529 control needed no source projection.

Same-stage native File/SQL and actual live backend proof, including
1529 membership, remain open. This document is an oracle scope and
intermediate implementation proof, not completed #817 acceptance.
