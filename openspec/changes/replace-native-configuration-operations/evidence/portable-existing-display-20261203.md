# Existing metadata header display changes

Selected-file native import of a generated Document synonym on 8.3.27.2214
and 8.5.1.1529 changed the existing object registry (`1a621f0f...si`) and no
other inflated SI cache content. The portable File/PG planner previously
classified both descriptor changes as harmless, then required an S1
structural operation and refused because no physical operation was needed.
The permanent CommonForm File regression reproduced the refusal.

The portable plan now admits a conclusively harmless changed descriptor only
if every raw difference belongs to the Synonym or Comment member of an exact
metadata header, including nested headers. All other fields must remain
identical. The recognized header layouts and member coordinates are schema
owned. The proof does not depend on the capped diagnostic-note list. The
registry update reuses the existing MSSQL pure `set_synonyms` and checks
complete record identity/order; the registry's service version is renewed.
The write joins the existing transactional File/PG publication and recovery.

The synthetic existing CommonForm regression now passes, and the negative
unit test refuses a non-display flag change, malformed localized framing and
conflicting duplicate header synonyms. All 27 File snapshot tests and the
new pure test passed. The native root synonym controls also establish that
the registry uses the configuration root UUID rather than its module-group
header UUID; retained root manifests are `dec6cefb9f121c8ca1b6aa4c01b353bb8e6cd9acd825370a1df4835566fea154` and
`862d85302223b470c518b5e83f47cffcdf074824457e056fc56f426fb26650c9`.

Root footer normalization and the additional existing HelpProps
default-language transition are separate follow-up work. Full-root native
imports and actual PostgreSQL display publication are not yet accepted by this
receipt. Mixed physical and display change coverage remains open.

## Existing root/display and HelpProps publication

The shared unsigned Configuration footer proof now also admits the exact
measured volatile footer while comparing raw display-header changes. It
still compares every pre-footer field. A further four native selected
Language-comment phases cross both profiles with default English/Russian
at the same `en_US` File locale. Although these stages hold no Help body
changes, native HelpProps keeps only Catalog/Document page URLs for the
configured default language. English keeps one of three pages; Russian
keeps all three. All Help bodies remain physically present. Native manifests:

- English 27 `73b91915aa79bcd95f8e833965f45617df845feb23b15206571cd442f23f351c`,
  85 `10f5cf6b5e97ca2f5c6748c6b1673bb8a888ff73963e0fa73443af95e52237e9`.
- Russian 27 `3f494bd016c3b7e28ca70bad98bfad9530378a9360b6b2523fa526617b243dbe`,
  85 `05fccf8a2f0b6d89fb6bd77531c06c46652dc01a95d9a8bcdb8a7ef7ab93dc65`.

Existing portable application now derives the default-language page
presence from the effective typed Help inventory, preserves unrelated
HelpProps entries/properties and renews only changed cache versions. Native
File stage replay before the fix published the wrong HelpProps on the two
English controls. After the fix all four language controls, four root
synonym/comment controls and four selected Help updates have exact DBSchema,
DBNames +16 SI, CONFIG and all six master-index streams. Each also has exact
backup and no-op repeat. The same comparison covers full-import controls:
of 24 fresh own stage applications, 18 are entirely exact, four are
otherwise exact but expose a native registry language-order difference, and
two still refuse the removed-Help-body inventory lifecycle. These are
retained follow-up cases, not hidden by the successful comparison.

Probe source SHA-256 `62e19e5c7f104e439e153c691b263a03694c5bc18e4951b7c5e9918962fe9653`,
executable SHA-256 `4a59fb30475b088b0c258c2c173d38d479e30b844428f12876913c11fc928a20`.
Exact successful receipt SHA-256 `1eb4f007082ab3be06acbcf1bd414c10d6ef5c9503a1ebf9f0486d9449b660cb`
is shared across exact cases. The master index and registry are handled
independently. Native PostgreSQL and MSSQL existing HelpProps publication,
other owner families, and new/removal lifecycle remain open.
