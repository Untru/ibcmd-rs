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
