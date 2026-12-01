# Tasks

## 1. Contract and reference evidence (#783)

- [x] Draft the proposal, design and requirements for the EDT and Designer
  XML routes.
- [x] Reproduce the external interface entries for matching source text in
  two contexts. Check the BSL projection and record the difference in common
  module synonym projection for the reference Designer export.
- [ ] Prepare paired clean-room configuration and extension sources and one
  external translation project.
- [ ] Record the Language Tool version and reproduce storage priority,
  casing, empty entries, `.lstr`/`.nstr` bindings and name collisions.
- [ ] Capture reference results for interface localization and RU→EN model
  conversion. Use them to complete the initial format/resource matrix.

## 2. Inputs and preview

- [ ] Implement Rust parsing and lookup for the measured dictionary formats
  and storage settings (#784).
- [ ] Resolve common logical addresses from both input formats and check that
  equivalent resources select the same entries (#794).
- [ ] Implement read-only inventory and an ordered coverage report (#785).

## 3. Interface localization

- [ ] Apply typed changes to metadata and managed forms (#788).
- [ ] Apply resource-bound translations in BSL and validate placeholders (#786).
- [ ] Support the measured MXL and data composition resources (#787).

## 4. Model-language conversion

- [ ] Resolve and translate supported BSL tokens and scoped symbols (#789).
- [ ] Update metadata and extension references with the shared rename plan (#790).

## 5. Workflows and acceptance

- [ ] Expose preview, apply and CF/CFE build routes through the CLI (#791).
- [ ] Expose shared read-only preview through the editor and MCP (#792).
- [ ] Run both modes on both source formats with the same dictionaries in
  offline CI, and verify native round trips and runtime behavior (#793).
