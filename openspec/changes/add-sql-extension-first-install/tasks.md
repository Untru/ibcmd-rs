# Tasks (#840)

- [x] Record the distinct initial-registration blocker and #817 dependency in #840.
- [x] Generate the exact synthetic 1.2.0.7 → 1.2.0.8 inputs; own CFE compiler and strict export reproduce all 57 proposed files on the three builds (not an SQL acceptance).
- [x] Implement and white-box test pure first-install identity/registry preflight, including duplicates and malformed identity (4/4 focused tests, physical-adapter guard PASS; no SQL writes).
- [x] Implement the standalone CFE/CAS graph validator and strict own-source proof adapter, sharing graph validation with the existing extension activation path; keep publication explicitly unadmitted.
  [Outer Configuration UUID verification](evidence/standalone-root-identity.md) additionally binds the manifest to the retained root descriptor, distinct from its internal module-group header.
- [x] Expose and verify the read-only first-install diagnostic: nine strict package checks and three live exact-build read-only registry observations; preserve the distinction between an unlocked observation and an admitted publication preimage.
- [x] Independently verify runtime applicability of original and updated own CFE packages on the three exact licensed servers: 9/9 in-memory checks including retained controls, explicit InfoBase scope, no persistent installation.
- [x] Seed and independently re-read existing main-configuration control records on all three disposable SQL targets, retaining their reference UUIDs before first installation; this does not replace extension-owned update records.
- [ ] Reuse the existing descriptor factory and complete CFE/CAS proposal, verify exact profile and all required initial registry/service fields with evidence.
  [First physical namespace allocation](evidence/first-namespace-allocation.md) is a reusable prerequisite already consumed by the measured registered-extension storage transition; it does not admit a new registry row.
- [ ] Implement guarded first registry/manifest publication, with atomic rollback and no modification of unrelated/opaque licensing state.
- [ ] Implement and expose first-install command, with explicit error before writes when exact profile or lifecycle evidence is absent.
- [ ] Proven live first install by ibcmd-rs only for 8.3.27.2214, 8.5.1.1150 and 8.5.1.1529; repeated install safely refuses.
- [ ] Own import/apply 1.2.0.7 → 1.2.0.8 with preserved values, reference IDs and writable added tables on lab SQL; repeat is no-op.
- [ ] Full CI, independent review, and published evidence.
