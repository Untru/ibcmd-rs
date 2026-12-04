# Admit exact MSSQL 8.5.1.1529 existing registry-leaf publication

## Why

Issue #817 requires our own configuration lifecycle on both platform builds
and all storage backends. Exact 8.5.1.1529 MSSQL already has independent
first-publication/storage evidence and complete ordinary root-registry
projection code, but its specific existing-registry-leaf capability remains
undeclared. A live own-only Role edit consequently refuses after preparing
the stage. New native source import/export is no longer part of acceptance;
the exact-build functional contract must be proved with our tool and the
frozen independent evidence, rather than aliasing another platform or
leaving the route permanently unavailable.

## What changes

- Admit only the exact `mssql.config.apply.existing-registry-leaf` capability
  for `platform-8.5.1.1529`, after its own transactional lifecycle succeeds.
- Reuse the complete typed root-registry, physical preimage, service epoch,
  schema, registration, extension and Role security guards. Do not declare
  generic MSSQL existing apply, dynamic/online activation, unmeasured schema
  changes or assigned-user transitions by this change.
- Verify compact generated Role membership, Rights and DefaultRoles edits,
  reverse application, repeat and stale-preimage refusal with only ibcmd-rs
  source operations on owned SQL databases.
- Distinguish actual platform-free functional acceptance from a native SQL
  same-stage parity claim. Retain the historical native File and exact-build
  SQL physical evidence read-only; do not invoke native source I/O.
