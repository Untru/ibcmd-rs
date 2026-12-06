# Extension creation/deletion oracle (prepared, not executed)

The retained 27/1529 registry controls, including the three native create
purposes on each backend, have not established a direct unsigned active
publication contract. No complete native named or same-stage deletion
pre/postimage was found in those controls. The prior default-descriptor
implementation and production creation refusal are unchanged.

The following compact lab harness is intentionally **dry-run by default**:

```powershell
python -B tools/extension-lifecycle-oracle.py --backend all
```

It checks the immutable earlier receipt indexes and prints the 36 planned
independent cases: two exact profiles, three backends; ordinary named/all
deletion, prepared-stage deletion, deletion with a shared text-body witness,
and unsigned artifact read/load/apply for each of patch, customization and
add-on. A refusal in one case cannot stop the independent controls for the
other cases. The native processes and SQL databases remain untouched in
dry-run. The 15 GiB File / 20 GiB SQL reserve guards are checked before new
paths and every non-cleanup operation. The dry-run measured available F:
space as 15.07 GiB, so no actual oracle was launched here.

After the operator explicitly frees sufficient space and authorizes a run,
build the research-only helper from the exact clean source commit. It has
no write-to-database action and no native signature-generation action:

```powershell
$env:IBCMD_BUILD_COMMIT=(git rev-parse HEAD).Trim()
$env:IBCMD_BUILD_DIRTY='false'
cargo build --locked --profile iter --example extension_lifecycle_oracle --no-default-features
# Use the actual example path under the selected existing CARGO_TARGET_DIR.
$helper = (Resolve-Path (Join-Path $env:CARGO_TARGET_DIR 'iter/examples/extension_lifecycle_oracle.exe')).Path
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $helper).Hash.ToLowerInvariant()
python -B tools/extension-lifecycle-oracle.py --backend file --profile 8.3.27.2214 --case native-delete --execute --confirm-owned-targets --helper $helper --helper-sha256 $sha --source-commit $env:IBCMD_BUILD_COMMIT
```

Select `--case native-staged-delete`, `--case native-shared-delete`, or
`--case unsigned --purpose patch` for the next independent cases. Use the
same script with `--backend pg` or `--backend mssql`; these use the existing
local lab PostgreSQL cluster/SQL Server, exact newly owned disposable DB names
and physical-file/cluster checks. SQL initialization uses the already sealed
empty-main candidate, not a copied extension registry. No production database
is selected. The script uses only the existing platform installations for
8.3.27.2214 and 8.5.1.1529. All run files, native data, temp files and receipts
are below the F lab root. A unique `.owned` marker binds the run; exactly two
private profile cache directories are reused serially within it. SQL bases
are dropped only through the guarded owned-target path; failures preserve
receipts and are not automatically repaired. File bases are retained in the
owned lab, not copied from the previous native evidence.

The unsigned CFE builder calls the already measured typed default graph
constructor with fresh identities and the ordinary standalone CFE writer's
empty descriptor. Its reopened graph validates every child digest. It
neither reads a signed manifest as a template nor extracts, synthesizes,
copies or modifies the platform's opaque 64-byte descriptor or `.ui`
licensing records. The harness attempts native file export, ordinary native
load, check, apply and readback. It does not sign or force through a refusal.
`native_load_acceptance` and `active_unsigned_exact` are distinct: even a
successful native load/apply that rewrites the manifest or adds an opaque
descriptor is not proof of direct own unsigned active publication. The
strong gate binds the original authored artifact, all logical child hashes,
active registry root, generation-id readback, empty stage, complete graph,
and unchanged native readback. Retain the result whether positive or refused.

For the deletion cases, two independent disposable extension owners are
created through normal native commands. The shared-body control adds separate
clean-room TextDocument templates with identical body content and fresh
metadata identities, preserving the native XML export and advancing version
to 1.0.0.1 in each edited tree. The prepared-deletion control is independent
of the settled one. An actual shared packed digest and its registry-rooted
physical presence before and after deletion are required; identical source
text alone is not evidence of CAS deduplication. The census reports per-table
row hashes, native File record-header generation fingerprints, SQL catalog
hashes, physical parts, active/stage manifest ownership and per-digest owner
sets. The reported references are observed logical owners, not an inferred
physical refcount field. Unreferenced retained CAS rows are explicitly
listed. Raw native registry and CAS bytes are handled transiently in memory
only; no raw opaque descriptor or licensing row is saved by the census.

The default empty-main case can prove unrelated service/registry/peer-body
preservation, but not preservation of nonempty application records. The
optional exact small authored `--main-cf` on F enables a nonempty metadata
control; the receipt records the actual presence of application records and
does not label an empty application census as a success. Populated data
acceptance still requires a separate measured clean-room record seed.

No `config extension delete` mutation route is enabled on the basis of this
preparation. Native results, full SQL/File preimage classification, and
independent review are required before either creation or deletion can be
claimed implemented.

Offline preparation checks at `b8b8ebc6`: the dry-run listed all 36 cases and
verified all three frozen receipt-index hashes; the PowerShell census parsed
without errors. `cargo test --locked --example extension_lifecycle_oracle
--no-default-features` passed both tests (six in-memory unsigned CFE
build/reopens, exact part-length and unowned-stage refusals, hash-only
projection). No native command, SQL connection, or newly created F lab path
was used in these checks; live SQL query/transport and native behavior remain
unverified until the operator-authorized oracle run.
