# Pull-request verification

## ADDED Requirements

### Requirement: Pull requests run the focused portable round trip

Every pull request SHALL run the combined-corpus round trip on Windows with the candidate's own binary and pinned native XML. Configurations SHALL use both the CF and file-infobase routes, and CFE, EPF and ERF SHALL use their corresponding container routes. The required Windows, OpenSpec and Quality status names SHALL stay stable. Full offline and release verification SHALL remain available after merge and for release, including Linux.

#### Scenario: A candidate is tested before merge

- **GIVEN** the pinned combined configurations, extensions and external files
- **WHEN** the pull request checks run
- **THEN** Windows compares the candidate's written and re-exported files with the native references without invoking installed 1C or live SQL
- **AND** they do not build release archives or run the entire workspace suite on the PR critical path

#### Scenario: A cold-cache measurement is requested

- **GIVEN** a pull request explicitly labelled `ci:cold-cache`
- **WHEN** the pull request checks run
- **THEN** the normal required Windows check still runs and a separate Windows job uses the same candidate, corpus and comparison with an empty Cargo registry and target and no cache restore or save
- **AND** the timing evidence distinguishes the queue, dependency fetch, pinned fixture checkout, candidate build and comparison

#### Scenario: Compiler cache reuse before merge

- **GIVEN** a successful trusted master run populated a compiler cache, or a labelled isolated cold run just compiled the candidate
- **WHEN** a subsequent compilation uses the cache
- **THEN** the pinned compiler cache tool serves content-addressed compilation results, while Cargo rebuilds the candidate and every round-trip comparison still runs
- **AND** ordinary pull requests may not write or persist compiler cache entries; the isolated benchmark may warm its own disposable cache and must demonstrate a hit after cleaning local Cargo packages, with identical reports

#### Scenario: A commit reaches master

- **WHEN** Offline E2E runs on a push to master
- **THEN** it runs the complete platform matrix including unit and integration coverage, packaging evidence and release boundary audits

### Requirement: The PR gate reports diagnostic outcomes before returning its verdict

The round trip SHALL measure all applicable cases before returning its comparison verdict. Each required route or container family SHALL complete at least one combined case comparison against platform-proven native files. A refusal alone SHALL NOT satisfy this coverage requirement. The gate SHALL publish reproduced known gaps, resolved gaps, new or changed gaps and totals using the reviewed baseline without modifying it. A new or changed gap SHALL fail the required check after reporting. An infrastructure failure or absence of a complete report SHALL NOT pass the gate.

#### Scenario: A known issue and new failures coexist

- **GIVEN** a reproduced known gap and two distinct new regressions
- **WHEN** the round trip completes
- **THEN** the report includes the known gap and both new regressions, and the required check fails

#### Scenario: A known gap disappears

- **GIVEN** a recorded gap that now round-trips correctly
- **WHEN** no new or changed gaps are found
- **THEN** the report identifies the fix and the check passes without rewriting the baseline

#### Scenario: The corpus omits a required family

- **GIVEN** the corpus no longer includes any platform-proven combined EPF case with native comparison files
- **WHEN** the round trip measures the other combined cases
- **THEN** its report names the missing EPF coverage and the required check fails even if all other comparisons match their expectations

#### Scenario: The only cases in a required route refuse conversion

- **GIVEN** all combined cases for the file-infobase route are known refusals
- **WHEN** the round trip records their outcomes without completing a comparison to native files on that route
- **THEN** the report includes the refusals and the missing file-infobase coverage, and the required check fails
