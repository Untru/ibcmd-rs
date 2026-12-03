# Native local extension registry queries — 2026-12-03

Scope: `infobase config extension list` and `info --name` for File,
PostgreSQL and MSSQL. This is a measured read-only checkpoint of #817,
not proof of extension mutation, remote or authenticated commands.

## Oracle controls

Both 8.3.27.2214 and 8.5.1.1529 ran independent tiny, generated extension
controls. No typical configuration or external data was needed. Native
ibcmd SHA-256 identities were respectively
`11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b` and
`4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20`.
Three extensions were created with patch, add-on and customization purposes;
the native read order is patch, customization, add-on (then registry order
within purpose), not creation order alone. Empty list emits no bytes.
`info` selects the exact name (case-sensitive, unlike extension export),
and a missing name returns the measured native failure. An omitted required
name/unsupported argument fails before a connection.

File controls additionally span the existing tracked compact prepared,
applied and mixed 27 snapshots. Prepared roots have zero active digest;
mixed prepared changes preserve the original active digest. Native flag
updates distinguish safe mode, unsafe-action protection, the independent
security profile string, active state, local distributed-use and scope;
UTF-8 quoted/backslash and UTF-16 profiles are measured. The native version
and digest change only after publication of a modified extension. The raw
envelope header distinguishes unsafe-action protection (a1/a2), not
platform generation. The independently encoded profile field precedes
metadata and shifts the version range; an empty profile is not a bool.
Unknown/nonempty next-generation registry and unresolved master are not
admitted. The old extension write/adoption guards remain explicit about
their previously measured empty profile and wire envelope.

Both SQL controls start with the own compact empty-core bootstrap, then
actual native extension creates and updates. The measured active registry
columns and row types are compared, and all persistent rows/catalogs before
and after native queries are identical. No SQL native package is required
by the candidate. SQL readers lock/protect both registry relations within
one session, check schema, topology/RLS visibility and census, refuse
next-generation contents, duplicate identities and malformed envelopes,
and publish no partial list. Native output consists of ten fields, with
exact quoting and active digest base64. Internal lines use LF and Windows
uses a final host newline; Linux-native byte output was not measured.

Original local immutable evidence aggregates (SHA-256):

| Control | Receipt |
| --- | --- |
| File 27/85 aggregate | `f2e761545b0756cc08796e53af1766df9ae5951a0afd02255366eb9a25337346` |
| File prepared/applied/mixed | `05b31fc44b51566f7eddf4e1d4b949ddc9f78755625cfd8a2b26a711365ed5f1` |
| File flags, profiles and version stage/apply | `f2e02fbf8cd0eb64c76bd20dbdf758affbc736ad3d541d4daa2d44784cc7a1eb` |
| PostgreSQL 27/85 native registry | `dae62000f0dcf34a94ea5c2e9e45fde85c2f5a2ad1da3b27127e89ed97967f97` |
| MSSQL 27/85 native registry | `1b43dab4f1a8e5f858b0521c76c109fb8fcd5dd5edc3624e4264ab60456f2a30` |

## Sealed candidate replay

Candidate commit `a85d1e27cbabb5c76617fb563a5f018a8fca4485`, embedded
`dirty=false`; executable SHA-256
`fe4b58ce7162b3c4ebc7e76806439dcb46f8af9f0a71c63c079b9d6f4b1b69f0`.
The candidate runs with empty PATH and explicit local connection settings.
It does not run the native oracle. Compare stdout, stderr and exit code
exactly against saved native receipts; compare the input File SHA-256 or
complete SQL row/catalog snapshot before and after every query.

| Backend | Native byte parity | Negative refusal/nonmutation | Aggregate receipt SHA-256 |
| --- | ---: | ---: | --- |
| File | 29/29 | covered by permanent tests | `676701da8c97517169a5e23ffb25f574046f57f1be17df2c457208c5ec345657` |
| PostgreSQL | 14/14 | 12/12 | `baf8d44535859d869b0cb130c051b38e35ccb468475f639f26bb344b4b0d0b74` |
| MSSQL | 14/14 | 12/12 | `f980ee9b128b61a7e67d8268d123e2a8aacac403c40f50b865e13efafe5585dd` |

Each SQL candidate case restores the actual frozen native active registry
rows into a separately created temporary core. MSSQL rowversion is assigned
fresh by the server; it is not part of the queried fields. This is a
registry-only replay (no CAS clone), intentionally testing that inventory
does not require CAS reads. Negative cases cover live NGS, PostgreSQL
row-level security or MSSQL name-width drift, and malformed envelopes.
Both commands refuse before stdout and leave those inputs unchanged.
All independently owned SQL disposables were dropped with absence readback.
Initial script-only replay failures from Windows non-ASCII argv/JSON
encoding were corrected to explicit UTF-8/ASCII JSON escapes; the final
receipts use the same unchanged candidate binary.

## Local regression proof

Failing-first at `bee1fc849`: the registry decoder test
`native_header_and_named_profile_are_independent_security_fields` refused
the native header; the CLI test
`native_registry_queries_report_active_digest_in_prepared_and_applied_states`
refused the command. Both underlying failures were fixed in `153542ca`.
`ba0bfa0c` preserves the original extension write/adoption admissions and
adds exact version range handling; `a85d1e27` adds PostgreSQL wire, lock,
failure and rollback controls.

- Registry and FileDB targeted tests: 7 passed.
- `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_extension_export:: -- --test-threads=2`: 15 passed.
- Root library extension, activation, parser and help filters: 59 passed.
- `cargo test --locked -p ibcmd-rs --test integration --no-default-features dropin_cli:: -- --test-threads=2`: 16 passed.
- `cargo test --locked -p ibcmd-config-apply --lib file_apply::context`: 5 passed; old adoption preimages still accepted/refused as measured.
- `cargo clippy --locked -p ibcmd-schema -p ibcmd-mssql-extensions -p ibcmd-filedb -p ibcmd-config-apply --lib -- -D warnings`: passed.
- OpenSpec strict validation passed.
- Physical adapter policy passed. The baseline change is one new inventory
  file with zero occurrences; no existing baseline entry changes.

The complete integrated CI/review still belongs to the enclosing #817
change. Native live SQL prepared/mixed registry states, next-generation
publication, Linux-native byte oracle, new extension mutation, other
extension commands and authenticated/remote routes remain open.
