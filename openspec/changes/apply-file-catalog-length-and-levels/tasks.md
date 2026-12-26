# Tasks

- [x] 1. Reproduce both full-import failures and the unchanged control on each build with the synthetic inputs from #1513.
- [ ] 2. Verify the complete File seed mapping at creation and first apply. Test that an existing mismatch reports the table and both numbers before any write (#1513).
- [ ] 3. Compare held and target storage for CodeLength 9 to 11 and LevelCount 2 to 3 separately, including fields, indexes and service dependencies (#1513).
- [ ] 4. Implement only proven File transitions under the existing publication guard. Check populated data and refusal of unsafe or mixed edits (#1513).
- [ ] 5. Record six separate build and property results, including active CF readback, pending state, preserved data, backup and repeat apply. List limitations separately (#1513).
- [ ] 6. Run targeted tests, strict OpenSpec validation, local CI and independent review. Attach reproducible commands and results to the PR for #1513.
