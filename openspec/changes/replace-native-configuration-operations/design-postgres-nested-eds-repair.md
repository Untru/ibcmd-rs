# PostgreSQL recovery of a measured nested external source

The independent compact first-publication captures for 8.3.27.2214 and
8.5.1.1529 contain a Catalog, Document and one external-source graph with a
table, cube, dimension table and inline function. The status-100 captures
have the original core catalog and no NG relations. The status-200 captures have exactly the
three declared empty physical pending relations. Their current DBNames has
the measured reserved virtual-table prefix of the complete prospective book.
The core contains 52 entries. The late current book adds virtual EDBT entries
53–55 in order, and the complete prospective book has 59 entries and a
maximum number of 60, accompanied by 16 prospective SI rows.
The recorded native rollback retains the stage and service rows, returns the
two schema markers to idle and removes just those three pending relations.

The initial PostgreSQL implementation refused the status-100 copies at the
prospective Files vector and the status-200 copies at the original DBNames comparison.
Both refusals occur before modification. The scope of the change is the
exact, complete retained preparation and its own apply on either profile.

## Verified planning inputs

Recover the nested graph from the held ConfigSave descriptors. The graph must
have an unambiguous root, declared child ownership and complete descriptor
roundtrip or equivalent typed validation. The two hidden dimension-field IDs
come from that same bound descriptor and must be distinct and unique in the
complete identity census. Verify the inline function descriptor structurally
without executing its expression. The read-only plan derives virtual EDBT names and
cache entries, the full DBNames and SI maps, the actual physical parameter
table and the complete Files owner/vector inventory. Build this proof on the
current schema and planner interfaces using `feeac8b41`, `048dda83a`, and
`a9422cd96` as the measured reference. Neither source import nor a connection
to an external source is needed for this recovery.

The retained prospective owner names bind the canonical UUID to the staged
generation. Compare the complete owner payload to the planned nonempty
virtual schema using bounded and fully consumed framing. The measurement has
different compressed lengths for equivalent full owner bytes. Compare the
raw owner vector exactly, including its generation, and require a fresh
mobile identity on continuation. Keep the original physical rows in the
held snapshot. Projection only prepares the ordinary planner input.

## PostgreSQL custody

Use the current held transaction and catalog checks. For the measured early
cut the current book equals the core book and the prospective book and SI
are absent. For the measured later cut, the current book must equal the
proved reserved prefix of the independently planned complete DBNames, and
the full prospective DBNames/SI must match the plan. Preserve both book
records and the SI storage. See the recorded typed prefix and preparation
checks at `fc720370f`. Full validation precedes all writes, including a no-op
report for an already repaired preparation.

The rollback validates the complete pending declaration, owned physical
relation identities, definitions, indexes and empty records under the
current locks. Only the declared pending relations and two measured markers
are changed. Own apply must rebind the same preparation proof and verify the
complete resulting schema, retained rows and generated registry. Keep the
existing failure boundaries for other object families and publication phases.

## Verification

- First reproduce both diagnostic cuts using the four independently captured
  compact PostgreSQL dumps. Require unchanged deterministic full logical
  dumps and exact cleanup after refusal.
- Verify bounded nested planning on both profiles against the independent
  complete descriptor, cache and schema reference. Include malformed shape,
  duplicate or aliased identity, unknown property and extra staged part.
- Verify status 100 as an exact no-op and status 200 as the exact historical
  rollback, then resume with the own executor. Compare exact held rows,
  physical identities, definitions, indexes and deterministic generated
  state. A repeated repair and repeated apply must be exact no-ops.
- Refuse changed name-book prefix, missing SI, corrupt owner/vector and
  changed or populated pending relations before reaching destructive DDL.
  Include both profiles and verify prior preimage and subsequent idempotence.

## Verified prerequisites

The reserved-name projection was tried against both restored status-200
captures with their complete held catalogs and rows. Each reached the
prospective Files vector check and refused with an unchanged complete logical
dump. The case with a changed prefix and the case with a nonvirtual entry
repeated in both books refuse in the scoped regression.

Both original dumps hold the same 907-byte root descriptor, SHA-256
`35dc596c335e980b93f4509f9892fd976f0cb8f120aa402e53e51ada7368fddd`.
The opt-in regression extracts the already-captured logical descriptor
offline. It first reproduced the absent nested inverse on the base. The
private validator preserves the exact root AST in both dialects and refuses
an altered inline-function presentation even when the rendered function
expression is unchanged. The actual captured representations are kept
outside source control.

The retained child test also checks all three child descriptors on both
profiles, using the full closed descriptor context and exact AST comparison.
For the two DimensionTable inputs the complete records match after changing
only two independently stored UUIDs, at four occurrences. The private child
inverse keeps the pair supplied by the descriptor and rejects a changed
bare parent reference. The measured order of virtual names is Table,
DimensionTable, then Cube.

## Measured status-200 rollback and continuation

The held recovery path reconstructs the measured owner with one Table, one
Cube, one DimensionTable and one inline Function. It compares the full
prospective owner schema and raw vector, the complete name book and SI and
the entire declared pending relation census. The typed PostgreSQL witness
keeps its generated relation name short enough for PostgreSQL to preserve
every automatically named NOT NULL constraint.

Both status-200 captures were restored to separate disposable PostgreSQL
18.1 databases and exercised with own `config repair --rollback` and own
`config apply --dynamic=disable`. Both commands succeeded. In both cases
the rollback removed exactly three empty NG relations and matched all ten
independent catalog and row categories. Repeating rollback and repeating
apply each preserved their full logical database dump.

The final DBSchema, column and index definitions and application relations
matched the independently applied reference. All 19 deterministic service
payloads matched, including DBNames, 16 SI entries, the complete unpacked external
owner schema and the raw owner vector. The independent apply has a different
16-byte host identity in `_dbcopiesinfobaseuse._id`. The matching host
description and exact held bytes of the complete row were verified in each
copy, as were all other retained physical rows. Only database-specific names
and independently restored catalog OIDs were normalized when comparing
matching schemas. The original archives remained unchanged, and both
disposable databases and working directories were verified absent afterward.

| Platform profile | Status-200 archive SHA-256 | Repair / repeat / apply / repeat |
|---|---|---|
| 8.3.27.2214 | `213c519fb67621d24b529133e1bfb49237f672c36fafad510a78213bc2a33284` | pass / unchanged / pass / unchanged |
| 8.5.1.1529 | `1f2fc22b8f03249a27f55a9acc1e3d286213d015fb34ddeb83dd343ef4e3865a` | pass / unchanged / pass / unchanged |

The own Windows binary was built from
`2746bfdbef8b6bb8f779d92418a790cae52e2050`, tree
`4a262aa7a66c793aa65f023e4b639daf1188a39a`, SHA-256
`6f1a5b9ffad7ee6d0a88dbfcabeaf4270f24eea52abe86f4b4494f81d09280d0`.
The two-case replay receipt SHA-256 is
`0d152f859ba5913ab11d2f6b4bbbf840f271099ea726893b1d878e8f86afb3a1`.
This evidence covers those two status-200 configurations. Broader mixed
graphs, already-applied configuration migration and other backends remain
under the separate acceptance criteria of #884.
