# Design: EDT 2026.2.2 XML-2.20 project profile

## Context

Stage 1 analysis (`target/analysis/stage1-empirical.md`,
`target/analysis/model-delta.md`, `target/analysis/gates.md`) established:

- The installed tool is `1c-edt-2026.2.2+21` (`product.version=2026.2.2`,
  `eclipse.buildId=2026.2.2.21`); its CLI reports `2026.2.2.21`.
- The XML schema layer at runtime 8.3.27 / XML 2.20 is unchanged: `Mcore.xcore`,
  `Mapping.xcore`, DCS and chart `.xcore` are byte-identical to the 2025.2.3+30
  evidence corpus. `MdClass.xcore` has three content changes (`HTTPMethod.HEAD`,
  removed abstract distribution support, one import), `Common.xcore` renames one
  literal, `Form.xcore` makes `adopted` persistent. The serializer bundles moved to
  a new generation (`form.export.xml 10.1 -> 12.0`, `form.model 14 -> 16`,
  `metadata 18 -> 19`, `core 26 -> 28`).
- A genuine 2026.2.2 project (combined coverage corpus, 339 files) is read by the
  legacy reader with 0 errors and 0 opaque entries in 0.43 s; the diff against the
  installed EDT export has 55 lines in three serializer classes only (LF module
  text, child-object order, BOM on `Interfaces/*.xml`).
- The registered `.cf` route writes Format16 by default, which the installed
  8.3.27.2214 refuses; its Format15 container loads, applies and exports. This is
  already recorded in `docs/evidence/cf-config-save.md:20`.

## Decisions

1. **The profile is data plus one exact admission in the codec.** The model is
   selected explicitly (`--source-profile edt-2026.2.2-xml-2.20`); dispatch stays
   keyed by the XML dialect `2.20`, so no new writer rule is introduced. The
   profile remains `experimental`.
2. **No cross-model relabeling.** The legacy profiles keep their `edt.tool-version`
   and evidence. The installed build is not written into a profile; the profile
   declares the writer/model coordinate and the evidence records the installed
   build separately.
3. **Exact admission only.** The codec lists the model verbatim; no prefix,
   range, nearest-version or `latest` fallback. An unlisted declared value fails
   with a diagnostic naming the declared value and the admitted set.
4. **Evidence-bound profile.** An EDT project profile is selectable only with a
   non-empty evidence list. The new profile references the Stage 4 capture
   evidence; until that evidence exists the profile stays `experimental`.
5. **Runtime/dialect coherence is enforced where it already exists.** EDT->XML and
   XML->EDT already refuse `PROJECT.PMF Runtime-Version` that disagrees with the
   dialect (`crates/ibcmd-edt/src/codec.rs:75-118,803-810`,
   `crates/ibcmd-edt/src/directory.rs:399-406`); the new profile uses the existing
   path. A profile-shape test additionally pins the `2026.2.2 / 8.3.27 / 2.20`
   coordinate so a registry typo cannot defer the failure to the first conversion.
6. **The `.cf` route is two steps and Format15.** `convert` XML 2.20 -> CF must
   pass `--target-revision format15` (or `cf bootstrap --base-free --platform
   8.3.27.2214`, which always writes Format15). The default Format16 is
   documented as not loadable by the installed 8.3.27 platform. No direct
   `(Edt, Cf)` route is added: composition is the verified path and a direct route
   would hide which step refused.
7. **No vendor and no schema edits.** `crates/ibcmd-edt/vendor/morph1c` is pinned;
   `crates/ibcmd-schema/data/*` is generated evidence bound to `2025.2.3+30`.
   Re-extracting a 2026.2.2 evidence corpus needs the vendor import tooling and
   maintainer approval and stays outside this change.
8. **Workflow list.** The change is not added to the OpenSpec list in
   `.github/workflows/offline-e2e.yml` while this is a local PoC; adding it makes
   the change a merge gate and is the maintainer's decision.

## Rejected alternatives

- **Relabel `edt-2025.2.3-*` to 2026.2.2**: destroys provenance and the existing
  evidence; explicitly forbidden by `docs/edt/current-model-inventory.md`.
- **Auto-detect the model from project framing** (LF files): LF is written by
  several tools; the existing source-only framing facets already handle it and do
  not prove a tool version.
- **Repoint the DCS/choice writer-rule release** (`crates/ibcmd-xml/src/dcs.rs:45`,
  `crates/ibcmd-xml/src/form_choice_parameters.rs:119`) to 2026.2.2: those rules
  were extracted from 2025.2.3+30 bytecode; repointing without a new extraction
  would assert unproven semantics.
- **Add a direct `(Edt, Cf)` conversion**: hides the intermediate XML contract and
  duplicates atomic-publication/refusal logic; the two-step route keeps each
  refusal attributable.
- **Retarget the compatibility matrix**: there are no EDT routes in
  `compatibility/matrix.json`; EDT-endpoint routes are a separate decision.

## Risks

- The 2025.2.3+30 writer rules (DCS, choice parameters) may be silently applied
  to 2026.2.2 projects. Mitigation: the profile is `experimental`, the evidence
  states the pinned rule release, and the change does not claim unrestricted
  current-schema support.
- New 2026.2.2 model constructs outside the pinned XML-2.20 schema are refused
  fail-closed (unknown descriptor/body codec) or recorded; the PoC evidence names
  the exact corpus and build.
- The EDT install and platform binaries are x86_64 under Rosetta on an arm64
  host; speed numbers are labelled accordingly and are never mixed with native
  arm64 measurements.
- The macOS lab harness expects an external volume; the PoC evidence is captured
  with an isolated workspace-local configuration copy and is labelled
  `POC_NOT_LAB_ACCEPTED` until an external immutable lab run exists.

## Verification

`cargo xtask check` for the touched crates/suites, the focused
`edt_conversion_cli` integration suite, the composed `.cf` route with the
installed 8.3.27.2214 `config load`/`export`, the OpenSpec strict validation, and
the Stage 4 evidence on a genuine 2026.2.2 project (clean-room public corpus and,
externally only, the private ZUP project).
