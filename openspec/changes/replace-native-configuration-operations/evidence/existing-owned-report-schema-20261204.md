# Retained Report-owned Template and MainDataCompositionSchema publication

## Test-first refusal and architecture

The ordinary actual File import/apply test first reproduced the refusal
`changed existing template has no active body [body-row-unreadable]`.
Independent frozen native preimages reproduced it in both additions, and
`the conservative gate refuses descriptors, the restructuring check names
no change in them` in both removals (8.3.27.2214 and 8.5.1.1529). All four
refusals preserved the staged database byte-for-byte. Receipt SHA-256
`4b36f1488f7476628997742160e6078021572db988853172580a27a837fcd058`.

The new ordinary projection binds the complete retained owner descriptor,
schema-owned Template membership, optional typed body and exact version
census before publishing. It edits the owner's ordered registry subtree,
including the global first-use class table, without changing any unrelated
record or root membership. The Report main composition property uses a
named descriptor slot, requires its declared DataCompositionSchema body,
and verifies the previous HelpProps reference before writing the new one.
Unknown owners, mixed unproved owner edits, missing bodies, bad references,
or inconsistent physical/deletion inventories refuse. The same proof drives
File/PostgreSQL publication and the MSSQL held snapshot/epoch plan.

## Exact native controls

The four native first-publication preimages are independent, synthetic,
and approximately 3.72 MiB per applied 1CD. Each platform's pair differs
in the authored source only in the retained Report descriptor and its owned
MainSchema descriptor/body. Control manifest SHA-256 values:

| Runtime | Plain | MainSchema |
| --- | --- | --- |
| 8.3.27.2214 | `f0dcf99cc833aae45978f73838d261b0446a8d20d0807ba17c35d7499aac2a97` | `87fc3011a883eca4cd87a32b4923fbc6a2461c3e4043b8b20dfdc55348461a82` |
| 8.5.1.1529 | `86fb8392a9bc406863675d7660075f80d785f3cb8d938d3c28ca8329161baff8` | `7a1252d99fbfc62e3a85b34140811a9c39176a0f16c900cfd12d40c417df8951` |

`tools/replay-existing-registry-leaves.py --matrix report-schemas --controls
<frozen-lab-root> --execute` verifies those manifests and their source,
applied-file and row-snapshot hashes. The candidate exports the frozen
target from a disposable read-only copy to obtain canonical source for the
three changed paths. The actual target database, re-read with the pinned
independent reader, supplies the registry, HelpProps and physical oracle;
no native process runs in the candidate environment. No full native export
comparison is asserted by using the candidate's canonical donor export.

The sealed build of `451ae2f77dddbf3319cf1d6183d553346717cc53`, dirty=false,
has SHA-256 `3d2a8233bafa36e809d0308fd3c85c91cb419a6b6c1f45e083a9ebb70a59d2ec`.
Independent reader SHA-256
`7a938692f43a2ce70165e28e81818c0eb753901ac433fefb56490615f6c6fe0b`,
replay SHA-256
`d1e02b0ca797b3e3237fac191694f94241a2a768c21b6f4bc88e957cbd41890c`.

Receipt `own-report-schemas-registry-matrix-3f46c45ce9b9489fb1f708ab376ce9a9/manifest.json`,
SHA-256 `dec40d526172fb49baa9a2560bc2919289d98dd026e97dca47856f3a1ba1b17c`.
**56/56 commands** succeeded. All four cycles have exact forward and reverse
XML (excluding ConfigDumpInfo), complete unchanged non-service physical
table definitions/data, an empty stage and byte-identical no-stage repeats.
The entire inflated registry and HelpProps match the independently measured
native target in all four forward directions, and restore the original
inflated bytes in all reverse directions. Reverse compression differs in
all four class membership cycles, so the strict harness remains 0/4 and
logical is 4/4. No required criterion is hidden or discarded.

The earlier same-product receipt
`be0a9960675fbbc53a9c1c3821475597355ee29d08cdf0efc2bb8353a9172315`
showed a physical JSON mismatch against the archived reader representation.
Fresh readings of the very same frozen native database hash identified
only the `keys` field representation difference in 71 non-service tables
per profile. Both exact registry/HelpProps streams still match the original
archived snapshots. The final receipt compares every non-service table,
including keys, between candidate and native using the **same** independent
reader, with no field excluded.

## Regression verification

- Generated File CLI: byte-identical forward/reverse source tree, registry
  and HelpProps restoration, unchanged physical data/schema, no-stage
  repetitions on both exact profiles. The English donor DCS title is
  authored with the independently measured Russian built-in parameter
  spelling for the Russian fixture, not ignored in the comparison.
- `existing_report_schema_projects_exact_registry_and_properties_both_directions`:
  both exact profiles, both directions, entire cache payload matches, and
  missing main body / wrong prior HelpProps reference are rejected.
- `report_schema_membership_binds_sql_and_portable_service_effects`: four
  locked SQL/portable plans, exact target cache payloads and unchanged schema,
  including a stale HelpProps preimage rejection.
- The full enabled config-apply suite and engine lib/bootstrap suite passed
  before the final equivalent named-property and test-source refinements;
  the three targeted regressions above and all-target clippy for the three
  changed crates passed on the final code. Strict OpenSpec and the policy
  guard pass. Two zero-occurrence file records extend the policy inventory;
  all 463 prior records are byte-identical, with no new literal allowance.

## Own-only live SQL acceptance of the measured Report pair

`tools/own-report-schema-sql.py` derives canonical plain/composed sources
by exporting verified disposable copies of the four frozen controls above
with the sealed own executable. Their complete source trees differ only in
the three authored Report paths. The candidate creates real MSSQL/PG
databases, imports and applies the plain seed, adds the declared main
composition schema, removes it again, and repeats apply after each state.
Each transition checks the exact source tree, ConfigDumpInfo member
identity, ordered unrelated Registry records, active descriptor/body
census, DBNames, no stage, unchanged catalog and nonservice tables.
The entire inflated Registry and both other inverse SI cache payloads
also compare byte-for-byte against the frozen plain and composed native
service snapshots (three comparisons in each of three states per case).
The historical inputs are rehashed before and after use.

The clean candidate `4732c6d014917114a6a517a00f9a4b80eda7c7c9`, executable
SHA256 `56ea4f2a28854d8d855ed169244486b89ae814659c3c22e3e7c295d50406bbc0`,
passed all four backend/profile cases, eight directed states and 36 exact
historical service comparisons. Reproduction:

```text
python -B tools/own-report-schema-sql.py --binary <sealed> --binary-sha256 <sha> --commit <commit> --backend mssql --execute --confirm-owned-targets
python -B tools/own-report-schema-sql.py --binary <sealed> --binary-sha256 <sha> --commit <commit> --backend postgres --execute --confirm-owned-targets
```

| Backend | 8.3.27.2214 | 8.5.1.1529 | Immutable manifest SHA256 |
| --- | --- | --- | --- |
| MSSQL | add/remove pass | add/remove pass | `a5f1b601e149865b0976aa27d34bf038de70d701302817aa6f98a7244943bad0` |
| PostgreSQL | add/remove pass | add/remove pass | `0c3fad86bb762d3e87246c419dd922473e4635a4f6399ddecb36f0a6211d06db` |

Run directories: `own-report-schema-sql-0392b9dc56af4729a271354d17f54ea2`
and `own-report-schema-sql-1b90218cbfef406c862800046ac1ab68`.
Both manifests report `native_invocations=0`; all four owned SQL
databases were dropped and verified absent, and their disposable source,
seed/donor, scratch and SQL intermediate trees were removed per case.
This is actual live own SQL execution against historical service oracles,
not newly captured native SQL same-stage execution. Other arbitrary
Report variants, mixed structural/security/runtime stages and full #817
acceptance remain open.
