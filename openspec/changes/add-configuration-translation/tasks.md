# Tasks

## 1. Contract and reference evidence (#783)

- [x] Draft the proposal, design and requirements for the EDT and Designer
  XML routes.
- [x] Reproduce the external interface entries for matching source text in
  two contexts. Check the BSL projection and record the difference in common
  module synonym projection for the reference Designer export.
- [x] Generate an interface common dictionary and verify the context/common
  conflict and empty-context result in default Designer export.
- [x] Exercise the RU→EN script conversion and the EDT admission of the
  synthetic Designer extension linked to its base.
- [x] Prepare paired clean-room configuration and extension sources and one
  external translation project. Verify the expected values and preserved
  identities using the offline pair generator and the translation CLI.
- [x] Record the Language Tool build and measure case matching, empty and
  missing entries, modern resource bindings, legacy admission and name
  collisions under the measured routes.
- [x] Capture reference results for interface localization and RU→EN model
  conversion. Record the observed coverage and the resource and platform
  probes required for release acceptance.
- [x] Measure configured Language Tool reader order with two individually proven
  eligible providers and reverse the order on the same input.
- [x] Include this change in the pinned strict OpenSpec check in offline CI.

## 2. Inputs and preview

- [x] Implement Rust parsing and lookup for the measured dictionary formats
  and storage settings (#784).
- [x] Resolve common logical addresses from both input formats and check that
  equivalent resources select the same entries (#794).
- [x] Implement read-only inventory and an ordered coverage report (#785).

## 3. Interface localization

- [x] Apply typed changes to metadata and managed forms (#788).
- [x] Apply resource-bound translations in BSL and validate placeholders (#786).
- [x] Support the measured MXL and data composition resources (#787).

## 4. Model-language conversion

- [x] Resolve and translate supported BSL tokens and scoped symbols (#789).
- [x] Update metadata and extension references with the shared rename plan (#790).

## 5. Workflows and acceptance

- [x] Expose preview, apply and CF/CFE build routes through the CLI (#791).
- [x] Expose shared read-only preview through the editor and MCP (#792).
- [x] Run both modes on both source formats with the same dictionaries in
  offline CI, and verify native round trips and runtime behavior (#793).
  See the [acceptance record](../../../docs/evidence/translation-acceptance-20261201.md).
