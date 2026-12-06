# B2.3: main base-free database staging Source policy

The same ordinary portable compiler used by reviewed B2.2 is now selected
by the real File/PostgreSQL shared base-free staging adapter and the MSSQL
base-free bulk-stage adapter. The row identity and ordering contract is
unchanged; the source entries are moved into the checked duplicate index,
File/PG retain the sorted map, and MSSQL preserves the original row order.
Physical parts use checked actual `u32`/`u64` conversions and fallible buffer
reservation, without an input-size or expansion quota. The existing
strict export verification, backend locks/transaction and refusal semantics
are retained. File and PostgreSQL ordinary XML staging also check
cancellation at the existing publication boundary; a cancelled File
private generation cannot replace the original. Compatibility constructors
and the explicitly research-only oracle compiler selection remain separate.

## Public failing-first controls

The test-only checkpoint `ffa3b8917` adds two actual public integration
tests. The fixture is a generated empty Configuration from the public File
fixtures plus the exact generated Coverage CommonTemplate descriptor on
each of 8.3.27.2214 and 8.5.1.1529. The source first contains a small valid
TextDocument; then the template is replaced with the complete 2,430,003
byte BOM-prefixed text from B2.2, SHA-256
`ff2c53356e77f9072a2b7768e8188fd22e220c883d0af9c9cb06572c164ce170`.
No private configuration, database or large committed asset is used.

`cargo test --locked -p ibcmd-rs --test integration file_infobase::base_free_ --no-default-features -- --test-threads=1 --nocapture`
failed both tests after the small source controls passed. File import
reported `decoded payload ratio 491520/2377 exceeds the configured maximum
200:1`; the real script-only MSSQL bulk staging route reported the failed
base-free TextDocument body. RED log SHA-256:
`0ef3a4bfde9427413e974cff8d2e9756116bf9b405eca0b48bf43db55c2a93e1`.

The first Source-enabled run fixed both staging routes, and the MSSQL
script-only test passed on both profiles. File then exposed the next actual
bound at first apply: the common resource validator allocated the
compatibility decoded TextDocument and refused the same ratio, despite
the complete correctly staged body. Intermediate log SHA-256:
`2b40c5485d47295f7ac87da060ecc413159591f5462689ed7ccc63f5d6218a9b`.
The planner now verifies the complete raw stream with the existing Source
decoder's streaming verification API, retaining the packed body without
materializing its plaintext. No other template grammar or explicit
compatibility decoder is changed.

## Completed targeted acceptance

The two tests passed on both profiles. They independently reconstruct the
complete physical parts and inflate every byte of the staged TextDocument;
the MSSQL test reads the actual generated BCP file, including part number
and declared full stored length. A small source, then the large valid
source, succeed. A late malformed descriptor leaves the previous File
database and backup or previously generated MSSQL BCP unchanged. The File
test performs real own apply/export, checks the complete active body and
empty ConfigSave, compares the exported text exactly to the original,
and proves repeated apply leaves the whole database hash unchanged.
The platform path and discovery environment variables are absent in all
candidate executions.

Final targeted log SHA-256:
`271cddea64323def226e6b0aa974ba61aec5ba87e35b800839cace9077b9574b`.
The focused compiler-family streaming verifier test passes, including the
unchanged deliberate bounded refusal, truncated/trailing inputs and typed
interruption. The generated test inputs live in automatically cleaned test
scratch directories, not retained native caches. No native executable or
live SQL operation was needed for this targeted proof.

The shared PostgreSQL planner is covered by the File test, and MSSQL's
actual compiler/bulk script path is covered by the BCP test; neither fact
proves live SQL execution. Both live SQL backend proofs are still required.
Existing-base overlay, other semantic template payload codecs, XML
parser/graph allocations and the remaining resource-policy frontiers stay
open. This evidence does not close #817 or the full resource policy task.
