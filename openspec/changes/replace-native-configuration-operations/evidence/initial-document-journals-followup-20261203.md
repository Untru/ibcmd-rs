# DocumentJournal shared fields, qualifier domains and index composition

3 December 2026, platforms 8.3.27.2214 and 8.5.1.1529. This extends the
initial journal component in `b191d4397da0ad373bf175087467018049cb86e3`
without changing its complete descriptor or asset-inventory admission rule.

| Independent verification | Result |
| --- | --- |
| Retained and fresh native successful apply controls | 53/55 exact: complete DBNames, DBSchema, CONFIG promotion, generated table inventory and 848/848 SI |
| Original exact controls | All 19 final stage report SHA-256 values unchanged |
| Additional actual own File applies, including nullable indexed fields | 34/34; 204/204 generated relation records and entire field/index definitions, including 34/34 journals; 544/544 SI |
| File transaction contract | 34/34 original backup exact, staging empty, no-op repeat byte-stable, inventory and CONFIG exact |
| Bootstrap test suite | 126 passed, 0 failed |
| Metadata-model lib tests | 95 passed, 0 failed |
| OpenSpec strict and physical-adapter policy | Passed; no change to policy baseline |

The two non-exact successful native *apply* controls are earlier 8.5 numeric
and two-additional stages whose native versions inventory has a pair-count
mismatch. The candidate correctly refuses both. Fresh controls of the
same two variants have complete versions inventories and pass exactly.
Thus every valid stage in the retained journal set is exact; the closed
versions validator was not weakened.

## Native rules established by new controls

- Shared index and field identities are reused if a physical document
  already introduced them. A journal-only shared field gets its field
  number before the journal's own column index allocation, and its
  shared index number after the own indexes.
- Own additional-order columns extend ByDocDate and the other own
  additional-order indexes. Shared indexes do not extend ByDocDate or
  own indexes; a shared additional-order index includes all the own
  additional-order columns. A plain shared index contains only its
  field and Document.
- An own column mapped to only some registered documents is nullable;
  a shared field also becomes nullable if any registered document
  lacks the common attribute. Explicit shared content for the journal
  and every registered document remains non-null.
- Finite string qualifier union keeps the maximum length; fixed+fixed
  remains fixed, variable+fixed and variable+variable are variable.
  Finite+unlimited string pairs fail native XML import on **both**
  profiles and the planner refuses that union.
- Numeric `8,2,Any` plus `10,0,Nonnegative` becomes `12,2,Any`,
  i.e. maximum integer capacity and fractional scale with the broader
  sign. Date plus Time merges to DateTime. Other competing primitive
  qualifier combinations still fail closed.
- Document Number strings of differing fixed lengths stay fixed at the
  largest length. The native 7+9 fixed controls on both platforms
  require `FixedString(9)`, not `VarString(9)`. Existing single fixed,
  numeric and numeric/string mixed controls remain exact.

Unindexable unlimited/LOB physical keys remain refused. The schema-owned
qualifier discriminator and stored indexing enumeration have no
application-object name special cases.

## Red-first and replay evidence

- `7085ef4937ddd64f0aa586e0b5ae47e242b21af9`: both pattern-union
  regressions failed with “type union has competing primitive qualifiers”;
  the integration test's additional-order key ended at `_Marked`
  instead of the other own field.
- `0f001b24de1df24c0017b33ebfbb18b898c5c5a9`: fixed-number regression
  failed with `NVarChar(9)` instead of native `NChar(9)`.
- Green: `cargo test --locked -p ibcmd-metadata-model --lib` and
  `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`.
- `cargo build --locked -p ibcmd-config-apply` produced the File apply
  candidate. All 34 additional disposable copies were processed with
  the native executable absent from PATH; the reader compared complete
  physical definitions, index order/keys/prefix lengths/uniqueness,
  record content and service rows with the frozen native applied images.
  Only case in physical identifiers and page addresses are excluded from
  descriptor comparison. Random generated application identifiers are
  checked under the existing first-publication seed contract.
- Replay binary SHA-256:
  `2cf4011114ae9004835688cfaedfb7c718f8cbd3da0c45e20f8746c8e96ce474`.
  Own File verifier binary SHA-256:
  `7b3ddb0d22c766c71bc1f5c9fb75b6132566c300f281ad6ccf85e9823db6e889`.
- Sealed aggregate of all native manifests, original stage hashes,
  before/after replay reports and own File reports SHA-256:
  `b7a40159c4c63cca940305f3422ec1364686a9b729ec121c0928f9577e44f311`.

These are synthetic controls and direct File readback of the candidate's
written tables, not new native XML exports. The previous initial-journal
component includes native XML readback of its 19 controls. The native
laboratory reserve prevented launching additional XML readback sessions
for this follow-up; no original or newly measured native oracle was
overwritten. The SQL apply path shares these verified physical plans;
the initial-journal SQL recovery evidence is retained, but this follow-up
does not claim a new live SQL roundtrip.
