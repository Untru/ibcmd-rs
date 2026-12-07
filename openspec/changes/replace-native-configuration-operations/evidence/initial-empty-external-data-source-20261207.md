# Ordinary empty ExternalDataSource first generation

Bounded re-integration on `54f260aabb7cd9ae39850e967ee7425fae65cf68`.
The historical independent measurements were made on 8.3.27.2214 and
8.5.1.1529. Retained references (not new runs):

- `784f29a01:openspec/changes/replace-native-configuration-operations/evidence/initial-external-data-source-20261203.md`
  records 8 completed native cases, 54 owners, 128 complete SI rows, and
  the measured empty relation/allocation/registry order. Manifest SHA-256
  `417D0C19DB8D4F8CCF30094011DD553C2772B58A9038D2FAB90E2B3ADD3C252B`.
- `43c166856:docs/apply/evidence/native-first-external-source-files-20261203.md`
  records the exact 18-byte empty payload and the staged-generation vector,
  including both-profile count transitions and the interrupted dword
  emission witness (not complete first publication at that count).

The port uses the current closed typed registry-only descriptor validator,
retaining the modern DefinedType path unchanged. Its additional scope is
only empty external declarations with ordinary Language/CommonModule and
measured Catalog/Document members; no nested or other metadata cohorts.
No external connection or stored parameter values are read or written.
A pre-existing owner registry or parameter relation is refused.

## Exact local controls (synthetic planner, no native or DB execution)

- RED: `cargo test --locked -p ibcmd-restructure-engine --test bootstrap empty_external_sources:: --no-default-features --quiet`
  on the base with the new positive test: failed at the explicit
  missing first-application schema/service-generation refusal.
- GREEN: the same command passes both integration tests: 8 measured
  profile/cohort shapes (1/12 standalone roots and 1/13 mixed roots,
  generated ordinary field/section members, both profiles). All three
  lock modes are represented. Assertions cover complete logical relation,
  empty seed set, DBNames order, three exact generated pairs, unchanged
  TypeSets, packed owner payload, and canonical generation-bound vector.
  Negative controls include aliased late generated IDs, phantom nested
  owner, unmeasured mixed cohort, pre-existing owner/vector and extra
  staged asset.
- `cargo test --locked -p ibcmd-restructure-engine --lib external_sources::tests::native_owner_vector_count_widths --quiet`
  passes the measured inline/byte/word/dword boundary checks.

The policy inventory adds exactly one empty record for the new module;
all previous guarded occurrences are byte-identical. No dependencies or
gate behavior changes.

## Independent review: exact admission fences

On `eeab0c171644b2c455597ea81b763dcab3500a55`, two additional regressions
failed as expected (2 passed, 2 failed):

- a sole case-variant empty parameter relation without a corresponding
  DBNames allocation reached the later duplicate schema census rather
  than the early EDS refusal;
- a fully compiled lower-compatibility stage was admitted despite the
  absence of matching measurements.

The corrected planner uses the validated case-insensitive initial schema
census to reject existing relation names at admission, and requires the
configuration compatibility to match the measured platform profile,
Version8_3_27 or Version8_5_1 respectively. The same integration command
now passes **4/4** tests, including exact/case-variant relation controls
and the lower compatible configuration shapes on each profile; the
owner-vector unit command remains **1/1**. Physical policy, formatting,
and strict OpenSpec validation pass without changing the baseline again.

This evidence establishes the shared planner, not a new live File,
PostgreSQL or MSSQL lifecycle and not interrupted-stage repair. Existing
later-generation and repair refusal boundaries remain in force.
