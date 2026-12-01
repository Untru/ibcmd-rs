# Tasks

- [x] 1. Add failing regressions for the initial query and certificate policy (#572).
- [x] 2. Implement explicit SQL 2019+ admission and client-side initial result handling.
- [x] 3. Bind preparation and all staged parts to the locked publication transaction.
- [x] 4. Prove supported/unsupported, concurrent mutation, long binary and rollback cases.
- [x] 5. Measure SQL 2019 import/native apply/full cycle with exact provenance.
- [x] 6. Pass targeted tests and `cargo xtask check`; document support and limits.
- [x] 7. Add a failing external-tools transport control, refuse it before any request, and verify both trust settings separately from engine admission.
- [ ] 8. Pass aggregate local/GitHub CI and fresh independent review. The exact three baseline comparisons have separate first-pass policy approval; final code review remains required.
