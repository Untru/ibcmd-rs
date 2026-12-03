# Native-free first publication: predefined WebSocket clients (#817)

Measurement date: 2026-12-03. Candidate `33541b9d829db51aaa871953e5bb16c135f6fdfa`,
`cargo build --locked --profile iter`, `build-info` reports `dirty: false`.
Executable SHA-256: `f3ba53d1c927a0147acd7443859b7fae294b8f215071c9bc57c95a6d65982829`.

The reference is a generated compact configuration with four WebSocket
clients (default, nondefault connection settings, automatic connection, and
non-predefined). Native first publication produces three records in the
existing core `_WebSocketClients` relation; creation and import alone leave
it empty. The two measured native File infobases are each about 3.37 MiB.
The frozen reference manifest hashes are
`d96bd3ceccf6d3c05294cdf25b7196dd74f852ef9b1f15e7457761ec08327eda`
(first publication) and
`21c64bbe0823733eacad43f38f91d1019b376ff1157ad81f880f0c19febd91fe`
(header-map ordering controls). No native platform executable is used for
candidate creation, staging, application, export or recovery. Native
references are read-only; the CF route saves a disposable copy of that
reference with the candidate, then loads the CF into a separately created
empty infobase.

| Profile | Backend | XML import lifecycle | CF save/load lifecycle |
|---|---|---:|---:|
| 8.3.27.2214 | File | pass | pass |
| 8.3.27.2214 | PostgreSQL | pass | pass |
| 8.3.27.2214 | SQL Server | pass | pass |
| 8.5.1.1529 | File | pass | pass |
| 8.5.1.1529 | PostgreSQL | pass | pass |
| 8.5.1.1529 | SQL Server | pass | pass |

Twelve of twelve real CLI routes completed; there are no failed routes in
the final matrix. Each route creates an absent disposable infobase, stages,
applies, exports and repeats apply/export. All eight physical cells of each
record are checked: the seven non-ID cells are byte/value-identical to the
reference, including the typed connection-parameters storage, exact-case
header strings, quote and ampersand, proxy/auth settings, timeout, URL and
boolean flags. The three IDs are distinct valid generated v4 identities,
not copies of the descriptor owner. Repeat apply retains the exact records
including the generated IDs, consumes no new generation, and repeat export
is byte-identical. The six deliberately compact source XML files are
semantically equal on output; four are byte-identical, two differ in XML
formatting and the generated `ConfigDumpInfo.xml` is the only extra file.

File checks the pre-mutation backup byte-for-byte against the staged file;
reading a separate backup copy also confirms an empty core relation and the
exact stage/service preimage. SQL Server and PostgreSQL reject deliberate
record drift in recovery before changing any other data, then recover the
exact original stage and empty existing relation once the drift is removed.
PostgreSQL additionally rejects a copied artifact with its required core
seed proof omitted and its manifest downgraded. Every disposable SQL
database is dropped and absence is verified. The lifecycle proof concerns
metadata/record storage, not runtime connection to an external WebSocket
server.

| Receipt group | Count | SHA-256 of run index |
|---|---:|---|
| File, XML and CF (both profiles) | 4 | `ab352f5e58118363b95aeacfa6ecdf019edf03214b98e45ac13bcda64a176d3d` |
| PostgreSQL, XML | 2 | `df13d80b1ee4e1c3d0f2466cd5bc3f96093a1318993f5b21801a984559e70e04` |
| SQL Server, XML | 2 | `f4d49fcbd59c45f428233acf8c38569276b956b4ae3bbc0c0162ee3ec34d039b` |
| PostgreSQL, CF | 2 | `c4342b686c0f7f3f1889ef5799a85a6ae654e55bca66c2bf9a8a0c0f0c26757e` |
| SQL Server, CF | 2 | `1406f7fe26b1a29d0b91749bfcf57592ed5271b0a34f1540c7045657cc3b5b48` |

The immutable aggregate SHA-256 is
`21e35a3e4ba9e6c41316fac6dcf8c680cb0761d52b8c46f0abd2902be670a61d`.
Its verifier checks the exact candidate, native control manifests, each
receipt, all command stdout/stderr and every recorded snapshot hash. Raw
database images and machine-local paths are not committed.

## Boundaries and independent gaps

- Native header-map serialization is unordered: four-header controls
  observed different native permutations depending on insertion. The
  candidate preserves exact-case keys and last-assignment values with a
  deterministic map writer; arbitrary map iteration bytes are not claimed
  native-canonical. The measured default, two-header rich and auto-connect
  rows match their complete native storage values.
- This is first publication and repeat/no-op. Later changes to the set of
  predefined WebSocket instances are a separate existing-configuration
  transition.
- The complete physical DBSchema is byte-identical. There is a separate
  DBNames discrepancy in this no-application-storage control: the native
  header/entry count is 53/53 and includes the reserved nil-UUID `Consts`
  entry numbered 53, while the candidate leaves the empty-baseline 52/52.
  Exact shared SI rows are 16/16; taking DBNames into account yields 16/17.
  This is independent of the seeded core relation and is not hidden by the
  WSC parity result. The CF Config difference is the new `versions` row;
  native-vs-own XML root serialization/generation rows also differ.

## Verification

The bootstrap regression initially failed because the core seed was absent;
after implementation the full bootstrap suite passed 192/192. The config
apply library passed 281 (13 explicit live/fixture tests ignored), and the
first-publication integration suite passed 3/3. A separate XML comparator
regression was observed red on the dropped entity references; after the
exact-once reference fix `plan::tests::` passed 7/7 and
`mssql::stage_guard::tests::` passed 32/32. Affected crate clippy with
`-D warnings` and physical-policy guard self-tests passed. The newly scoped
physical-adapter module contributes zero guarded literal occurrences; the
full policy guard must be exercised against the merged parent baseline.
