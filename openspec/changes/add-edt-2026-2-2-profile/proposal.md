# Change: add the explicit EDT 2026.2.2 XML-2.20 project profile

## Why

Every current EDT capture uses an installed 2026.2.x tool, but the only declared
writer models are `edt-2025.2.3-xml-2.20` and `edt-2025.2.3-xml-2.21`. The
installed build and the writer model are recorded separately as a compatibility
probe (`docs/edt/macos-oracle.md`, fixture provenance `installed_edt_build` vs
`writer_model_profile`), because no profile names the 2026 model. On 2026-12-09
the installed build was verified as `1c-edt-2026.2.2+21` (product.version
`2026.2.2`, buildId `2026.2.2.21`), and a genuine 2026.2.2 project was read by
the legacy reader without refusals: the model delta at runtime 8.3.27 / XML 2.20
is minor and the XML schema layer is unchanged.

The codec admits only `2025.2.3` and `2025.2.3+30`
(`crates/ibcmd-edt/src/codec.rs:33-49`), and the adapter diagnostics hard-code the
2025 profile list (`src/conversion/edt.rs:48-65`, `src/dropin/help.rs:118,233-234`).
Changing constants without a declared profile and evidence would relabel a model,
not support it. `docs/release-criteria.md:224-230` requires a new version to start
unsupported and gain an exact profile, clean-room fixtures, green evidence and
fail-closed refusals before any verified claim.

The owner's primary goal is a much faster offline EDT to Designer XML conversion
than the installed tool, with output accuracy first: speed is measured, but an
inaccurate output is never accepted.

Refs: local PoC (no upstream issue yet).

## What changes

- Add `profiles/edt/2026.2.2-xml-2.20.json` (tool `2026.2.2`, runtime `8.3.27`,
  XML dialect `2.20`, `edt.project-format=mdo`, non-empty evidence list,
  `status: experimental`) and register it exactly once in `BUNDLED_PROFILES`
  (`crates/ibcmd-compiler-families/src/profile_registry.rs:50-111`); update the
  registry count test `15 -> 16`.
- Admit the exact `2026.2.2` project model in the ibcmd-edt codec options. Model
  dispatch stays keyed by XML dialect `2.20`, so no new writer rules and no vendor
  (`crates/ibcmd-edt/vendor/morph1c`) changes are made.
- Derive the supported-EDT-profile diagnostics and CLI help from the profile
  registry instead of frozen literals.
- Require a non-empty evidence list for an EDT project profile and keep the new
  profile `experimental` until dated capture evidence for both directions exists.
- Tests for the registry shape, exact admission and its refusals, runtime/dialect
  coherence, provenance exactness, the evidence gate, both directions on a
  clean-room XML 2.20 fixture, and the composed `.cf` route.
- Document the two-step `.cf` route: XML 2.20 -> CF **Format15** (the container
  the installed 8.3.27.2214 loads; its Format16 refusal is recorded in
  `docs/evidence/cf-config-save.md`), followed by the platform load/export check.

## Impact

Profile registry (15 -> 16 bundled entries), the EDT adapter's option validation
and diagnostics, CLI help, the new tests and the change evidence. Existing
`edt-2025.2.3-*` profiles, the XML/platform profiles, the SQL/CF paths and the
compatibility matrix (which has no EDT routes) are unchanged. Unknown 2026
constructs outside the pinned XML-2.20 schema still fail closed; the change does
not claim unrestricted 2026 schema support and does not close BSP/ERP acceptance.
