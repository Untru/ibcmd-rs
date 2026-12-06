# File nullable registration key: independent runtime witness

The retained distributed registration row planner's first actual File test
refused before mutation with `_CONFIGCHNGR_1: nullable index encoding needs
native evidence`. Neither the frozen initial ExchangePlan controls nor a
read-only census of 893 compact historical File images contained a live
nullable numeric registration key. Do not bypass the complete index check.

## Independent data-only measurement

The two generated eight-file sources are 24440 / 25427 bytes. They contain a
public synthetic Catalog, a distributed ExchangePlan with explicit Catalog
content, a server CommonModule and a startup module. The latter writes two
synthetic Catalog items, creates an ordinary remote node, explicitly registers
both changes, and selects the first change for message 7 before recording the
second. It calls only the application data API (`RecordChanges` and
`SelectChanges`, documented since 8.0). An additional attempt to register a
configuration metadata CommonModule via the same API refuses parameter 2;
therefore these controls are **data** registration keys, not a native
configuration-apply measurement.

Both configurations were created, imported and applied exclusively with
sealed own candidate `6a180047465f4ef2cfa6854b5aa75520618dbb99`, binary SHA-256
`4165102e4e99f3c9712f6f9a73bda5c8d6d0403865ceedd8a9e72afbc39a322a`, empty
PATH, discovery variables removed. Then the exact native 1C Enterprise
**runtime** (`ENTERPRISE`, 8.3.27.2214 / 8.5.1.1529) wrote only the generated
application data and exited successfully. No native ibcmd, Designer, EDT,
configuration source loading or unloading was invoked. The resulting File
images each have 3,899,392 bytes. Their SHA-256 receipts:

| Runtime | SHA-256 of immutable image |
| --- | --- |
| 8.3.27.2214 | `649b5c275c6c50fd17647c9b2242ff39c5eb1c624a551112f44925a28b3aa3ea` |
| 8.5.1.1529 | `511e6b1ef6fd28c5c9d114f16005561a4f9e5357bffa1b002ddda7e836357bfd` |

The measured File `_ReferenceChngR55_1` key contains NodeTRef (4 bytes),
NodeRRef (16), nullable `Numeric(10,0)` MessageNo (7), and IDRRef (16).
Both images contain two live rows. The exact **minimized** key components
at the same position on the two independent raw native index objects are:

| Value | Seven stored bytes (hex) |
| --- | --- |
| NULL | `00 01 00 00 00 00 00` |
| 7 | `01 10 00 00 00 00 70` |

The null marker is followed by a special complete six-byte payload, not a
zero-filled field. The nonnull marker is followed by the existing numeric key
codec. The physical configuration change register declares the same nullable
Numeric(10,0) MessageNo component in its Node/MessageNo/MDObjID index. This
proves the component encoding independently of its surrounding owner ID.

Permanent RED→GREEN unit test
`nullable_registration_message_index_matches_both_runtime_profiles` uses only
these two sanitized measured components, with synthetic surrounding IDs.
The changed full File index verifier also compared **four complete native
index entries per image** (both indexes, both records) against the frozen
runtime data without modifying either image. Other nullable types/precisions
still require their own independently measured serialization rule. Neither
raw File databases nor application paths enter the repository.
