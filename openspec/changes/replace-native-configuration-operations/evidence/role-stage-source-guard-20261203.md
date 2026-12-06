# Bound native Role source verification at the stage guard

The outer compiled-load comparison was already corrected for the measured
Role View/Edit dependent denial in [Role source intake](existing-role-source-intake-20261203.md).
The full staged-export guard still compared Rights.xml using the generic
indexed XML comparator, which refuses native reordered objects and the
required dependent denials. A hash-identical shortcut could also accept
the original noncanonical body instead of insisting on its native intake
projection. Failing-first root test log SHA-256
`A52E160A033132545F9D47C0CD3143D6BE2D7F05A380FC3662ED287F32F56B02`.

`68c5e2686bfa857313d60f80e4ee0eabed40c54c` reuses the existing strict Role
comparator in both matching-hash and differing-byte paths of `TreeComparer`.
Only the exact `Roles/<owner>/Ext/Rights.xml` route and known Role XML
envelope are considered. For the measured semantic projection, the guard
reads `Configuration.xml`, the declared Role descriptor and only the Catalog
descriptors needed by the actual dependent-denial candidates. Every byte
stream must match its existing source-census SHA-256. The root must declare
each owner once, the descriptor's name, kind and nonnil UUID must agree,
and the existing Role source resolver works over those closed bytes. It
cannot reopen an uncensused metadata file. The Role descriptor is a body
owner, not a new kind of Rights target; the target vocabulary is unchanged.

The actual staged export is never normalized. A typed Role projection
refusal cannot fall back to the generic XML leaf comparison. The matching
hash branch still insists on the measured canonical dependent denial when
the source is a candidate for it. Partial scopes that did not capture the
required root/owner/dependency hashes cannot borrow this equivalence.
Unrelated routes and unmeasured Role envelopes retain their old comparison.

Permanent test `native_role_dependency_uses_only_bound_source_metadata`
generates both dialects from the pinned public scaffolds and binds a genuine
declared Catalog direct attribute plus its standard Ref attribute. It also
asserts that the former generic comparator refuses the same valid source
projection. The test proves canonical reorder/denial admission and refusal
for identical-but-unprojected input, altered Edit value, unknown attribute,
unbound root and a changed root, Role or Catalog descriptor after census.
The separate closed-source test proves an uncensused descriptor cannot be
read even when its same-named file exists on disk.

| Verification | Result | Log SHA-256 |
| --- | --- | --- |
| `cargo test --locked -p ibcmd-rs --lib mssql::stage_guard::tests --no-default-features` | 35 passed, no failures | `93A7F3E3240E1366A4E5B79631FEEEAE1D04ED9F39BCFCD8C701A809E14C9AAD` |
| `cargo test --locked -p ibcmd-metadata-blob --lib role_rights_writer::tests` | 6 passed, no failures | `8D61223D2AA90A561D1DE25DB40EAEF437CC484662C1B43C38AAD45D340FC1AC` |
| `cargo clippy --locked -p ibcmd-metadata-blob --all-targets -- -D warnings` | passed | `86D12781305697C4B2B50B88F8C4BB05FE307F5446F41661BBEA076B3C39F1B1` |

Physical-adapter guard passes with unchanged baseline. No new native run,
new F laboratory output, SQL write or full corpus was needed. This is the
complete source-stage comparator test scope, not a claim that the exact
integrated CLI/SQL Role lifecycle has already been measured.
