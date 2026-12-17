# S1-I, first section of a borrowed catalog (#1178)

## Input and version boundary

On Windows with SQL Server 17, use Designer and native ibcmd 8.3.27.2342.
The Rust command uses the declared platform-8.3.27.2214 apply profile.
This is a cross-build comparison. The 2342 profile does not declare this capability.

1. In a new Russian 8.3.27 configuration add a flat catalog Items, string code length 9,
   no owners, custom fields or sections. Use the standard catalog properties of the
   first catalog in tests/fixtures/eds-matrix with its children removed. Add a second, unborrowed catalog Auxiliary with one section and a string field before dumping the base. This seeds the generated-type registry. Without a pre-existing section class the planner refuses at registry lookup.
2. Add an active local customization Lab1178 with infobase scope and mapping by ID.
   Borrow the language and Items with their ExtendedConfigurationObject links. Give
   the borrowed objects independent IDs and no children. Apply in Designer and
   export the extension again to verify the two links.
3. Through an ordinary application session create one item with description Seed1178.
   Remove the startup module used for seeding and apply. Dump the infobase to DT and
   restore with native infobase create --restore into an empty disposable SQL database.
   Check one row in _Reference53, one in _ExtensionsInfo, four in ConfigCAS, none in
   ConfigCASSave, only SchemaStorage(0) and no X1.
4. In the exported catalog XML append Lines (ForItem, LineNumberLength 5) containing
   ValueText (variable string of length 10, DontIndex). Run native infobase config
   import files --partial --base-dir=<tree> Catalogs/Items.xml. Take a COPY_ONLY backup
   of this staged state and restore separate native and Rust twins.
5. On base 2f6d587e95277915650892f5dacc0a03008a9f32, mssql-config-apply
   --allow-restructure s1 --dry-run recognizes the added section and reports
   needs_native_apply with the active adoption and no table of its own.
6. On the native twin run infobase config apply --force --dynamic=disable.
   Snapshot before opening a session. Probe the catalog through the 8.3.27.2342
   thin client connected to an isolated ibsrv. Read code 000000001, start a
   transaction, append a line, write and read back Check1178, roll back and reread.
   Native result was Seed1178 rows=0 read=Check1178 after=0.

A preliminary run with LineNumberLength 9 produced numeric(9,0). S1 only builds
numeric(5,0), so that variant stays outside the exception.

## Final twins with Auxiliary

The first pair above established the registry prerequisite. For the final pair,
repeat steps 3–6 using the populated DT with Auxiliary. Both twins come from a
single staged backup. Run the program with mssql-config-apply --allow-restructure s1
--platform-profile platform-8.3.27.2214. Use the scripts in scripts/restructure-lab.

| Check | Result |
| --- | --- |
| snapshot.py, snapdiff.py before and after --rehearse | 75 tables, no schema, checksum or service-row change |
| Real apply | 76 tables. Four staged rows consumed. One new empty _Reference53_VT61 |
| VT physical order | _Reference53_IDRRef binary(16), _KeyField binary(4), _LineNo62 numeric(5,0), _Fld63 nvarchar(10) Cyrillic_General_CI_AS. All NOT NULL. Unique clustered key on the first two columns |
| dbschema_cmp.py | 51 entries per twin, same order, zero differences. DBNames equal after inflate (3705 bytes) |
| compare_tables.ps1 | _Reference53 one row and VT61 zero rows on both. Both EXCEPT directions empty excluding rowversion |
| compare_config.ps1 -ExactSummary | 7 rows per twin, 0 differences including timestamps |
| si_diff.py | 16/16 inflated rows identical |
| Extension state | ConfigCAS 4 identical rows, ConfigCASSave empty, registry and restructure table counts/checksums unchanged, no extension schema or X1 |
| Thin client on each twin | Seed1178 rows=0 read=Check1178 after=0 on both, using the transaction described above |
| Second apply | Rust nothing_to_apply=true, native reported no update required |
| Native XML exports and source-diff | 5 unchanged, 0 different, 0 only on either side |
| inject_failure.ps1 on a fresh restore | 51999 before COMMIT, unchanged digest, no NG table. Independent snapshots show no schema or row checksum changes, four staged rows remain |

The failure test used the through-apply script from a separate twin. Only this
negative test injected a failure. No manual SQL changed the input or the output.

Physical drift includes the random primary key name, rowversion, compression,
timestamps, .ui caches, siVersions and DBNamesVersion. Native also initialized
one _DbCopiesInfoBaseUse row and the Files rows MobileVersions.dat and
extd_props_cached/gc.mrk differed. See docs/apply/native-apply-trace.md for the
platform's first-apply bookkeeping. These are reported separately from the
exact Config, DBNames, DBSchema and inflated .si comparisons.

On a separate restore native import --extension prepared four ConfigCASSave
rows alongside the four main ConfigSave rows. Dry run refused, naming the
active and staged images. The extension remained enabled throughout.

For the same negative case, generate --through-apply --dry-run --script-output
before staging the extension. Running the unmodified plan after that import
raised 57406 (extension changed after planning). Comparing snapshots immediately
before and after the rejection found no change to the 75 tables.
