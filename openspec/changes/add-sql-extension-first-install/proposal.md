# First SQL extension installation without native source tools (#840)

## Why

The existing SQL extension import/apply path requires an already active registry
entry and an active CAS image. It cannot install CovCombined 1.2.0.7 into a new
lab infobase, so the #577 live data-retention check cannot start with ibcmd-rs
alone. The descriptor factory being developed under #817/#821 is a dependency,
not another implementation to fork or duplicate.

## What changes

- Define the first-install transaction's preimage, exact profile, roster,
  name/identity collision checks, and immutable proposal validation separately
  from an existing-extension update.
- Reuse the measured descriptor graph and manifest/CAS compiler from #817 and
  the existing guarded SQL activation/restructuring infrastructure.
- Admit a first-install writer only for exact platform and service-row layouts
  supported by evidence, with an atomic insert/publication and checked postimage.
- Test initial installation and subsequent additive update on disposable SQL
  databases without invoking native ibcmd, Designer, or EDT. Retained native
  oracle bytes may be read; unproven opaque or license-associated material must
  never be synthesized or copied to make an install pass.
