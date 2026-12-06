# Main metadata check: native controls

Two exact builds: 8.3.27.2214 and 8.5.1.1529. Small clean-room File databases,
around 3.4 MiB. Native `ibcmd infobase config check --force` on disposable
copies, with isolated native work directories. For every control, the before
and after whole `.1CD` hash was identical. The four ordinary cases for each
build are empty, complete prepared, applied and prepared with syntactically
invalid BSL. All succeed; the native operation checks metadata, not BSL syntax.

| Control | Number | Native result |
| --- | ---: | --- |
| Empty, prepared, applied, malformed BSL | 8 | success |
| Missing declared CommonModule descriptor (Config/ConfigSave) | 4 | integrity failure |
| Malformed delete list, still-present row, flags 42/-1 | 10 | integrity failure |
| Absent or duplicate absent row (flags 0/1) | 6 | success |
| Inline function or field identity (flags 0/1) | 6 | success |
| Orphan alias, valid empty/unlisted history, complete stage alias/marker | 10 | success |
| Malformed active history | 2 | integrity failure |

The ten deletion-list failures include both flags 0 and 1 for a still-present
descriptor, the malformed count and the two unsupported flags on each build.
Even a complete `versions` inventory does not make a contradictory deletion
list valid. These measured distinctions prevent both a false success and a
non-native refusal of harmless retained history. The root service uses its own
empty-signature envelope; strict descriptor parsing succeeds for all 1510 and
2402 actual UUID-bearing descriptors of the existing combined Coverage controls.

Immutable native index SHA-256:

- ordinary controls: `915d6f49922ba44411fecd07f002c2599e3f96b89b5b8fd097261d02e3791c93`;
- missing descriptor: `b5246fba2c029fcd74ada9cd6657d0bf7e027e8160365f6a693c29b336285f7b`;
- deletion list: `7843ffa7875a68b1702c94a3e841f9085a132ce9269b1fb79d2f36947b1b78f7`;
- additional flags: `84c7bf96630200809845b7fa541a451dfc19c2318e3f3616ba39e318639c411d`;
- inline identities: `234d495088c2f7d472e4c807725aaa5d8ab621bf57a25a05339389c8f4d5ac4f`;
- historical aliases: `ae95843de0c4ce9c7ee4d10fd2e6237020bd2a891aa3bf3ed2dbf3eb90ce9ff9`.

Failing-first: `058beb7715d6fca18a9bf0551fca69e01e31eefb` refused the command
on a valid applied control (exit 1, unchanged). The first implementation also
incorrectly accepted a malformed, count-mismatched `deleted` list; the native
comparison above requires failure. Permanent CLI regression checks valid/empty/
prepared, missing active or staged descriptor, absent and contradictory
deletions, exact success messages, no export and byte-exact nonmutation.
Library tests verify complete multipart census and refusal of nonempty
incomplete preparation. The independent cross-backend candidate matrix is
recorded separately from the native controls.

## Complete main-configuration read-only acceptance (2026-12-04)

One clean own executable, commit `3be9c81357aa04ab6f1b30f3e50cefb0db41ff50`,
SHA256 `14fbbcaea5e4572f26ae5c6a8a7c088d6e6b46c485fc700e09da2ed9ac8fe4e6`,
was used throughout. No platform executable was invoked. The frozen
48-case historical File index is bound by its recorded SHA256
`46fd275d09bb6906070003ba8040ea432e0632f81a1a182ae99856c45717399e`.
`tools/own-config-check-file.py` runs each case on a distinct disposable
copy, with and without `--force`, and proves byte-exact preservation of
both the copy and original. The two combined Coverage cases are included.

`tools/own-config-check-sql.py` exports immutable compact File seeds via
the same candidate and creates unique synthetic SQL databases. It checks
empty, prepared and applied states with and without `--force`. For the
negative controls it removes exactly one bound synthetic CommonModule
descriptor from Config or ConfigSave, independently verifies that no other
row or catalog definition changed in the setup, and invokes both check
modes. Each invocation compares the complete held row and catalog census
before and after. A failure must be the integrity diagnostic, not an
unrelated connection refusal. Every case also verifies no export was
created, then drops its database and confirms absence before the next case.

| Backend | Cases | Successful healthy checks | Expected integrity refusals | Unchanged / no export |
| --- | ---: | ---: | ---: | ---: |
| File, both profiles | 48/48 | 64/64 | 32/32 | 96/96 |
| PostgreSQL, both profiles | 4/4 | 20/20 | 8/8 | 28/28 |
| MSSQL, both profiles | 4/4 | 20/20 | 8/8 | 28/28 |
| **Total** | **56/56** | **104/104** | **48/48** | **152/152** |

The first MSSQL negative-control setup had correctly removed a row but
the lab SQLCMD count reader also saw the `USE` informational line and
stopped before checking. All four such targets were dropped and their
absence verified. The corrected runner uses the exact fully qualified
owned relation, verifies the scalar count and the independent census,
then passes all four MSSQL cases. No candidate code or expectations were
changed to turn that harness error green.

| Run | Manifest SHA256 |
| --- | --- |
| `own-config-check-file-22bdf3a6bc86484190cd32d6d3cc3376` | `583d125f3bedbd3e07360dc56cf73ff81c9c8aa38ed1e74adf0a82e42b3abaae` |
| `own-config-check-sql-f3a4a5f5f23e4f94ba78e408994ba090` (PG successful subset; MSSQL harness error) | `ff12e4d18b3a5cab0252b9225879823555ee5a093ca07fc88d5ad42f3b579c6b` |
| `own-config-check-sql-2a0da0751fda49498539951c836d1ece` (MSSQL corrected) | `0dcf9b44d61efb177b6f177c1af18901b8aa4e3b608dd7e593f5ef03babca9b1` |

All 12 attempted SQL targets and 48 File copies were removed with verified
absence; 312,240,107 bytes of inventoried scratch removed. Only synthetic
comparison receipts and compact logs are retained. This is the specified
main metadata integrity operation, not BSL compilation, extension check,
or interruption recovery. No claim of newly measured native SQL parity.
The exact standalone `native_export_status` regression
`config_check_is_read_only_and_rejects_missing_effective_descriptor` and
root `config_check_never_ignores_another_target_or_unverified_output`
both passed (1 test each, zero failures).
