# Existing SQL Server Enum reduction with retained reference data (#817)

## Failing-first control

The test-only candidate `d87301ef5` first reproduced the product's refusal
`SQL Server Enum reduction requires the dependent reference migration executor and recovery proof`
on an owned database with a genuinely populated Enum, six typed Constants
and two authored Catalog records carrying actual SQL Server rowversions.
The complete staged data, service and catalog snapshot remained unchanged.
Both the initial harness setup refusal and product refusal cleaned their
owned databases and scratch. The product-red manifest SHA-256 is
`08f3ce8562dce598a4c3f42ee35fb4bbb151deba29b870d7c55fee4726c67ec7`.

## Sealed own-only candidate

The clean `40cd0397a14828a161f4b907c79cfdca87b724d9` debug build (SHA-256
`79ae133e9a7b5151e7f97e3a3dcb176ab7c90066ddc160689259c7702ad7aa93`)
binds the schema-derived active reference predicate and conversion, original
row digests, complete selected/unselected catalog, and original partition
and HOBT identifiers. A private database-owner schema retains original
allocations through SWITCH; the public securable stays in place. Recovery
requires the complete sealed postimage and restores the original physical
generation, including rowversions. Finalization removes only the owned
retained generation and permits later public DML to remain intact.

The runner's first complete forward/recovery exercise exposed a duplicate
receipt label at the later-data step, after successful publication, exact
inverse, invalid-union refusal and no-stage repeat. It dropped the owned
database and removed 6,496,736 scratch bytes. The harness-only correction
`3e70db8be` allowed all subsequent cycles to use the same sealed binary.

```text
python -B tools/own-enum-order-mssql.py --binary <sealed-candidate> --binary-sha256 <sha> --commit 40cd0397a14828a161f4b907c79cfdca87b724d9 --reduction --execute --confirm-owned-targets
python -B tools/own-enum-order-mssql.py --binary <sealed-candidate> --binary-sha256 <sha> --commit 40cd0397a14828a161f4b907c79cfdca87b724d9 --reduction-without-matches --execute --confirm-owned-targets
python -B tools/own-enum-order-mssql.py --binary <sealed-candidate> --binary-sha256 <sha> --commit 40cd0397a14828a161f4b907c79cfdca87b724d9 --addition --execute --confirm-owned-targets
```

| Scenario | 8.3.27.2214 | 8.5.1.1529 | Manifest SHA-256 |
| --- | --- | --- | --- |
| Retained reduction with matching simple, generic and union references | PASS | PASS | `57827f011bc54cdaf2a40c35f785ba13418bc9821c3e4a4ed53473746c9e019f` |
| Same-count replacement with no matches | PASS | PASS | `36ee4ee95ffb5e733dd12dfc8cc4497ccadc768b91160942ff43e792fd15677b` |
| Additive membership regression | PASS | PASS | `ef45fbb5b5bf1d9a2059d915915e17e35ab09d07e3050bfdadbc97f508de08f7` |

All six live owned cycles passed (526 recorded steps including expected
refusals). Both populated reduction cases converted four dependent tables;
the simple, composite and multi-reference Constants and an actual Catalog
table were checked against the exact expected rows. Other types, retained
identities, unrelated rows and physical definitions remained unchanged.
DBNames, Registry, XDTO, generated order, exported source and ConfigDumpInfo
identities were checked. Both inverses restored the entire staged preimage
including the original Catalog rowversions, object IDs and allocation IDs.
Private-generation drift, invalid inactive union components and subsequent
application data changes were refused without overwriting the preimage;
explicit finalization preserved later public data. The no-match replacement
kept all application records and physical identities, without a retained
schema. Both additions still reject recovery after newly introduced
references or generated-row drift. Reapply and no-stage repeat passed.

Zero native source operations or native configuration tools were invoked.
Each of the six unique candidate databases was dropped and verified absent
before the next case; 37,084,976 bytes of owned case scratch were removed.
The receipts retain compact command, source-hash, result and cleanup facts,
not the database or source trees.

## Local gates

- `cargo xtask affected --base d907aa6a5` selected the `ibcmd-config-apply`
  crate and the later full CI gate.
- `cargo xtask check --base d907aa6a5`: all four steps passed (format, full
  workspace-crate Clippy, root compilation, config-apply tests; 485 tests
  passed, 0 failed, 47 existing live-only/explicitly selected tests ignored).
  Check log SHA-256 `b4735bd155619e1a2d5a2404270095605335ef5cd29e05331bce81b267b4c9b3`.
- `cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings`,
  physical-adapter policy guard and strict OpenSpec validation passed. The
  policy baseline adds only the new zero-occurrence file; previous entries
  remain unchanged.

## Remaining acceptance

This establishes the authored cohort on both exact profiles, not arbitrary
mixed structural changes or independent native same-stage parity. Wider
populated reference families (registers, tabular sections, complex keys),
identity/compressed/partitioned storage not covered by the current SWITCH
admission, and constraint collision controls require wider typed evidence.
The full parent membership and #817 remain open.
