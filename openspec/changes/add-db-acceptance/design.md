# Acceptance design

Use the existing property pilot for native inputs and historical P0 totals.
A fresh adapter owns each database. A shared driver owns the case directory
and reads the database through the adapter after every operation. Compare
file hashes against the expected edited tree, keeping ConfigDumpInfo.xml
separate. Check the independent marker and UUID as well as the content.
Reusing one database across cases could hide a failed create or a stale
stage. Missing privileges or an unsupported operation leave a visible gap.
Record cleanup failures even when the original operation failed.

## Storage and reporting

Place one control row in the existing synthetic catalog. A separate marker
table changes the schema under test. The File helper writes only a fresh
copy and checks the row and its indexes. SQL uses a generated database and
verifies its owner and identity before removal. If creation is uncertain,
leave the database untouched and stop the matrix.

For the three-catalog extension base, use the verified adopted object's
base UUID. Resolve one Reference through the main DBNames allocation
ledger and check the corresponding physical table before seeding.
Keep the early unsupported-extension check before database creation.

Keep raw diagnostics and cleanup paths in the local JSON. Render the
driver verdict, actual case counts, unrun cases, export differences and
separate P0 counts as Markdown. Validate replay filters against the same
case list used to collect the report.
