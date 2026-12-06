# Tasks — #817

- [x] 1. Audit all declared command/backend routes and process call sites;
  link existing open work without taking over another assignee.
- [x] 2. Implement atomic multi-table File publication with failing-first,
  invalid-later-target, late-refusal, growth and single-table compatibility tests.
  Evidence: [verification](evidence/file-publication-verification.md), source
  `3211a468`, 56 FileDB tests, full CI 37/37 and independent APPROVE.
- [ ] 3. Define and extract the backend-independent apply snapshot and plan
  from the measured MSSQL semantics without weakening admission or recovery.
- [ ] 4. Implement own File apply, including service state and restructuring;
  cover first load, subsequent changes and repeat.
- [ ] 5. Implement own PostgreSQL apply and remaining configuration routes,
  including transaction, DDL, migration and service state.
- [ ] 6. Complete the MSSQL classes still requiring native apply/repair and
  replace platform-tool dependencies of extension/managed routes.
- [ ] 7. Inventory and implement remaining native command families and options;
  a recorded unsupported command remains open acceptance work.
- [ ] 8. Prove the complete candidate cycle without native executables on
  both platform profiles and all three backends, including application data,
  failures, repeat and recovery. Preserve immutable manifests.
- [ ] 9. Run the required verification and independent review for each
  increment; close #817 only when its complete acceptance holds.
