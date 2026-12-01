# Strict physical apply-trace: real SQL Server provider and empty payloads

The isolated tiny-provider component was verified at ibcmd-rs source
`a061d0d14974fa30575c35b0a82d96c4588d12d2`, tree
`7212570ca1d5d1e17e0940c1dda774ac21e34805`. SQL Server 2019 version
15.0.2210.4, encrypted connection, `System.Data.SqlClient` assembly
4.6.1.6. Test inputs were an existing disposable tiny configuration from a
public fixture and a synthetic seven-column multipart file table. No
production application data or credentials are included. This is bounded
physical capture/verification evidence, not native apply acceptance.

## Reproduced behavior

- Existing actual provider capture: 40 physical parts, 532655 bytes, 34
  unique fully verified payloads. The exact strict diff dispatch at
  `fe18f766d13b213c03fb8cffefd61a34cedfa667` compared two actual snapshots:
  one and only one later multipart metadata change (Attributes 20 to 21),
  the joined logical file unchanged. Exact dispatch files remain unchanged in
  the current head.
- Historical FE18 live refusal controls: part gap, eighth column, 1048577
  bytes under a 1 MiB part limit, and zero content budget. All four returned
  nonzero, left `incomplete.json`, published no `meta.json`, and the full
  independent verifier rejected each incomplete result. The original tiny
  control state was restored and verified after each. These are historical
  FE18 results, not claimed as newly rerun on A061; the current executable
  delta affects only empty gzip-member creation.
- Historical FE18 valid zero-byte non-NULL payload failed because the .NET
  gzip writer emitted no bytes, which resulted in an invalid zero-length
  index entry. The fix emits a complete empty gzip member when raw size is
  zero and the writer produced no compressed data; a nonempty raw payload
  still cannot have zero compressed size. Strict verification is unchanged.
- Current A061 actual provider: added one valid non-NULL empty payload and
  one distinct SQL NULL payload with nullable headers. Production strict
  capture succeeded; complete verification: 42 physical rows, 532655 bytes,
  35 unique payloads. Independent SQL readback and physical TSV agree on
  all seven-column fields for the controls. Non-NULL empty has SHA256 of
  zero bytes and a stored payload; NULL has no payload hash or stored
  payload. Real empty gzip member is 20 compressed bytes, zero raw bytes.
  Reopened the new store from a second production SQL capture; verification
  passed with the exact same empty index entry and identical logical and
  physical views. Both pre-existing multipart rows and all other physical
  tables remain byte-identical.
- After removing only the two temporary synthetic rows, the entire healthy
  snapshot was captured afresh and verified: 40 parts, 532655 bytes,
  34 unique payloads. All eight physical table TSV hashes match the retained
  good actual-provider baseline exactly. Ownership, seven-column schema and
  known two-row data were read back before and after control mutations.
- Independent copy of this new whole snapshot and blob store was verified
  healthy. Corrupting one gzip checksum byte in a copy of the later
  300004-byte part caused the unchanged verifier to refuse with CRC error.
  Original pack bytes remained unchanged.

## Checks and boundaries

Independent targeted 2 portable tests PASS; both supported PowerShell
runtimes test real pack writer, complete gzip member boundaries, same-process
and reopened reuse, empty/NULL distinction, and full payload verification.
The earlier component author reports 74 portable tests PASS. The four
historical FE18 actual refusals used the same layout/reader/budget rules, which
were not weakened by the new helper. A fresh exact source review approves
the bounded component. Commands used the production `snapshot.ps1` with
`-StrictPhysical -DataChecksum full -ChecksumMaxMB 16 -ContentMaxKB 1024
-ContentBudgetMB 16 -PhysicalPartMaxMB 4 -GenericRowMaxMB 4 -DecodeMaxMB 4
-RowDumpMaxRows 1000` and production `verify_physical.py`/`diff.py` against
isolated new outputs. Negative tests lowered only explicitly tested bounds.
Authentication was supplied through environment. No application data,
production database or old failed blob store was touched.

**Outstanding:** real ERP attribute/new-database native apply cases, complete
write/transaction trace reconciliation, full local and hosted consumer gates,
and whole-issue acceptance. No native bootstrap, ERP, XE, release or merge
was performed as part of this bounded verification.
