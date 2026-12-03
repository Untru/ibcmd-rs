# Existing registry-only descriptor: EventSubscription (2026-12-04)

The historical native restructuring comparison (`docs/apply/evidence/
restructuring-check/validation.md`, case 1) classifies changing an existing
EventSubscription from BeforeWrite to OnWrite as harmless. This is a
classification witness, not a complete same-stage service publication.

A small generated File fixture contains only the empty configuration,
one Coverage document, its handler CommonModule and the public OnWrite
subscription. Re-importing the *canonical export* with only Event changed
to BeforeWrite failed on the 8.3.27.2214 product binary (SHA-256
`3c0b78cf0267450968d079f9c30fa83ba3d767e453925aa517e2fdf842d2e9e6`):
create, import, first apply and export exited zero; the next import refused
the edited `EventSubscriptions/CovEvent_OnWrite.xml` because the compiled
file did not export back identically. No platform command was available or
called, and no initial product limitation was removed from the guard.

The old offline compiler selected the header patch whenever a descriptor
kept the same children, so it could not express the non-header field.
The complete descriptor path is now selected for a measured registry-only
root leaf only if the saved native descriptor, decoded against the source
reference graph and recompiled, reproduces its complete AST. The ordinary
export guard remains in place. Unrepresented native descriptor fields and
adopted objects are not replaced by a guessed complete descriptor.

The rebuilt source-only candidate (SHA-256
`47c17d88fa0fc40185686291c2407530a0f91699b63076003698e5bc775e8c4c`)
then successfully prepared the exact canonical XML edit on **both**
8.3.27.2214 and 8.5.1.1529. Both refused at the next actual `config apply`
with `S1: the conservative gate refuses descriptors, the restructuring
check names no change in them`. The permanent root integration test was
seen red at this same guard, after the successful source import. This is
an independent failure of ordinary publication admission.

The portable ordinary planner now distinguishes a conclusive retained
registry-only leaf check from S1 storage restructuring. Its candidate gate
rejects membership changes, unsupported runtime/security kinds, unresolved
checks and EDS transitions. It then binds the exact modified descriptors
to the complete root registry projection, unchanged logical inventory and
locked backend facts; no registration or extension work is allowed in
this route. The existing epoch and Help/mobile service planner is used.

The actual File integration test passed after both fixes on both selected
profiles. It validated the locked staged graph (one retained descriptor,
no body or registry-header change), preserved application table definitions
and complete data rows, retained the exact registry bytes, consumed the
stage, and exported exactly the edited tree excluding ConfigDumpInfo.xml.
The independently run small File lab probe (seven commands per profile,
binary SHA-256
`3d9225107a5883fc28dac6695a4ad5f18d6530a4b6b011c833b74fda512d3da9`)
also succeeded, with no platform executable available. This is actual
File publication; the shared PostgreSQL plan is not yet a live SQL test.
The MSSQL selected-input gate and native same-stage comparison are still
pending. Do not infer publication of other root families solely from the
generic candidate predicate.

## Independent retained descriptor cohort on native File preimages

The same product route was exercised on disposable copies of the immutable
mixed-cohort native `applied.1CD` references (3,948,544 bytes each) on both
exact platforms. Each case changed only a single property in the product's
canonical export, using the same frozen case specification as the native
driver. The development binary hash was
`c0c7d67d2f2753003429287418e335519424214e2c9ca0743db4c085962ca20f`;
the read-only physical reader hash was
`e63035aef4d8fc8b0ad3a75bbb207e0220553fe8d843ef6e62b2e39033662dd3`.
The immutable local receipt SHA-256 is
`2e8fe255eaa2e9bf27a79f0ec1f721844d822df45cad2ad68e33031e60573bf1`.
This was a development candidate, not the sealed release binary. Each case
started from the unchanged original four-MB base; temporary images were
removed when the case ended. The entire native cohort remained unmodified.

| Retained property change | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| EventSubscription.Event | Pass | Pass |
| StyleItem.Value | Pass | Pass |
| HTTPService.RootURL | Pass | Pass |
| WebService.SessionMaxAge | Pass | Pass |
| Interface.Switchable | Pass | Pass |
| FunctionalOptionsParameter.Use | Pass | Pass |
| XDTOPackage.Namespace | Pass | Pass |
| SessionParameter.Type string length | checker unknown | checker unknown |
| DocumentNumerator.NumberLength | checker unknown | checker unknown |
| PaletteColor.Color | not a 27 family | Pass |

All 19 source imports succeeded. The 15 successful applications preserved
the entire registry, every non-configuration table definition and data row,
the exact edited XML tree (except ConfigDumpInfo.xml), an empty applied
stage and the byte-exact repeat/no-op file. For all four failed applications
the stored stage was preserved byte-for-byte. Both unresolved families
need separate native-measured service/storage rules; the current classifier
is deliberately not changed by a File experiment alone.

`tools/replay-existing-registry-leaves.py` captures this same disposable
matrix, with explicit binary and reader SHA-256 bindings and build-info
receipt; it returns nonzero when any case is unresolved. The permanent
EventSubscription integration test also passed a fresh reimport, repeat
apply, and exact export, and the negative security/runtime/structure
candidate unit test passed. Scoped Clippy (`-p ibcmd-config-apply -p
ibcmd-metadata-model -p ibcmd-restructure-engine --all-targets -- -D warnings`)
and strict OpenSpec validation passed. The preceding Role checkpoint
`992bbe7ee` passed all 36 `cargo xtask check --keep-going` steps and all
seven GitHub checks (three expected skips).

The native lifecycle driver now includes these ten isolated retained
descriptor property edits (nineteen cases), plus the original Role and
root leaf membership tests. Read-only planning verified every frozen
source/database/snapshot hash and exact one-file delta (53 scenarios
overall; the PaletteColor profile only exists on 8.5). The final planning
estimate was 4,385,916,773 bytes peak with the existing unchanged 15 GiB
reserve; available space was 16,159,129,600 bytes and the preflight refused
execution. This is not a native same-stage measurement.
