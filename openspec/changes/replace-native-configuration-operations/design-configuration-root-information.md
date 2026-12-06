# Existing Configuration scalar information (#817)

The historical native `p6_config`/`p6b_kinds` restructuring probe and the
exclusive Configuration Version probe classify `Version`, `Vendor`,
`UpdateCatalogAddress` and the five already-supported localized information
properties as nonstructural. See `docs/apply/restructuring-check.md`, sections
4.3 and 12. The full root descriptor reader and writer independently map
these scalar strings at the measured V67/V68/V76 property tuple positions.

The existing-source patch updates Version but does not update Vendor or
UpdateCatalogAddress. The raw display-only exclusive planner recognizes
localized information changes, but not the three scalar coordinates. Use
the shared Configuration property schema to bind these exact string
positions. Validate both changed physical values, compare every other
field by the existing strict rule, retain the existing root/footer and
conclusive-verdict gates, and do not extend the rule to roles, script
variant, compatibility, name prefix or unrelated metadata values.

Prove first and existing source readback, actual exclusive File publication
and repeat no-write on each exact runtime using a generated empty fixture.
Do not make a new independent native stage or live SQL parity claim from
this candidate-only proof. The old bounded/header-only compatibility path
for legacy Version remains intact where the larger tuple is not measured.
