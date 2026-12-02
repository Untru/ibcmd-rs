# Integrated verification of the current apply components

This is an intermediate #817 checkpoint, not completion of the full cycle.
The checked production source is commit
`1409e0fc9e424f7ed64cadf302daf0e639c664e3`.

## Whole-source gate and executable

`cargo xtask ci` completed with **39 passed**, exit 0. This includes the
physical-adapter policy and self-test, all required strict OpenSpec checks,
workspace clippy, workspace tests, root integration suites and root library
tests. The main integration binary passed 544 tests with three existing
opt-ins ignored; the root library passed 955 with seven existing opt-ins
ignored. The final temporary-directory check passed. No check, test or
baseline entry was removed to obtain the result.

The log SHA256 is
`b0d0edc90addb5f022dde52ae24a639292f9037d61b5664d257dc34e24a17dd7`.
The local gate does not run the release build, native micro-corpus parity,
SBOM or release audit of the offline matrix. Their existing gates remain
required; this checkpoint does not replace them.

A clean executable was built with:

```text
cargo build --locked --profile iter --no-default-features --bin ibcmd-rs
```

Its SHA256 is
`bb8d745aa0f50c84b00a0d1ad4f74aa174caddf62ad1aae2a67d169947ceed08`.
With an empty PATH, `build-info` returned the exact checked commit and
`dirty=false`, including when runtime variables attempted to override both.
The build excluded `platform-oracle`. Each candidate command below used an
empty PATH and removed platform-discovery and verification-override variables.
No native executable was invoked in these candidate cycles.

## Combined create and apply

All eight cases passed: PostgreSQL and MSSQL, each on profiles 8.3.27.2214
and 8.5.1.1150, through XML import and CF load. Each executed the compound
create/load/apply command, exported eight files including ConfigDumpInfo.xml,
and repeated apply without changing stored data. XML and CF exports matched
by complete file inventory and SHA256. The CF loaded into the separate second
database reproduced the first database's export.

PostgreSQL databases were created by the candidate. MSSQL databases were
precreated by the laboratory helper to place their data files on the lab
volume; this does not test the MSSQL missing-database creation branch.
Repeat comparison includes PostgreSQL DDL and sorted INSERT statements, and
MSSQL column types and all rows. The latter does not claim a complete MSSQL
index-definition comparison.

The completed manifest SHA256 is
`f21793125495e2647812eb2c8e60292b1d1b67131238bcd2eb6f33f344af4f23`.
All eight owned databases were dropped after their cases.

## PostgreSQL structural publication and recovery

Both profiles passed the current CLI cycle on fresh copies of the retained
synthetic references:

- stage a verified CF and apply the represented empty-table structural change;
- compare all 19 XML/CF files, including ConfigDumpInfo.xml;
- repeat apply and compare the entire canonical database dump;
- refuse recovery after unrelated application data changed, without mutation;
- refuse a damaged recovery pack, without mutation;
- recover and compare the full original DDL and row multiset exactly.

Three additional prepublication refusals per profile retain annotations on
the source row type, automatic array type and constraint. The complete
before/after database dumps match after every refusal. These checks retain
the catalog/type-identity safeguards of the reviewed empty-table executor.

The completed manifest SHA256 is
`798484a441f076af28552b01d8ac577fe249d881ef51c0005875b68b0e11a8f4`.
Both owned clones were dropped, absence was read back and a checkpoint
followed each case. The original reference databases were not written.

## Baseline and component boundaries

All 365 baseline file records from the previous published checkpoint remain
byte-semantically identical, including every fingerprint and count; their
serialized prefix is preserved. The current 374 records add only the nine
reviewed component paths. The baseline SHA256 is
`5bbfbddcd9e4bab9bd347200488723bcd60ce38963568ccff20d2dd5f6d30d6c`.
No external dependency or branch-protection change was introduced.

The integrated components have separate evidence for
[strict File extension context](file-extension-context.md),
[PostgreSQL catalog protection](postgres-catalog-final-verification.md),
[initial owned managed forms](initial-owned-managed-forms.md) and
[the rejected native versions-count dialect](versions-count-native-readback.md).
Each component received an independent review before integration.

[File multi-table RV measurements](file-rv-default-matrix.md) received a
separate independent approval after replaying all 18 saved snapshots, both
ordered-index reports and all 13 comparison groups. That documentation
checkpoint does not itself remove the production refusal.

Populated PostgreSQL migration and exact retained-generation recovery,
File multi-table RV/native85 migration acceptance, remaining metadata
families, extension/dynamic/repair routes and the complete backend matrix
remain open. Large CAS and whole-compiler resource work is separate; none
of it is claimed by this executable or this completed measurement.
