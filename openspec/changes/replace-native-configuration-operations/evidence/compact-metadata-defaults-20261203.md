# Compact main metadata input defaults (2026-12-03)

Both 8.3.27.2214 and 8.5.1.1529 independently accepted the generated
accumulation-register suite's compact recorder Document (`Name`, `Synonym`,
`Comment`, generated types and empty `ChildObjects`) and compact server
CommonModule (`Name`, `Synonym`, `Comment`, `Server=true`). The applied
native File states were retained and read using the existing own exporter.
Both native profiles stored and exported identical semantic defaults:

- CommonModule: ClientOrdinaryApplication=true, ReturnValuesReuse=DontUse,
  and the other omitted flags false.
- Document: NumberType=String, NumberLength=9, NumberAllowedLength=Variable,
  CheckUnique=true, Autonumbering=true, Posting and RealTimePosting=Allow,
  RegisterRecordsDeletion=AutoDeleteOnUnpost, DataLockControlMode=Managed,
  with the remaining exact scalar and empty-collection properties declared in
  `ibcmd_schema::metadata_source_defaults`. The default input-by-string field
  resolves the document's own standard Number field.

The scope is restricted to these exact compact main-descriptor inventories.
No partially specified descriptor or explicit malformed property is completed.
The shared input normalizer feeds the descriptor compiler and strict staged
roundtrip comparison, preserving all existing source lexemes. A permanent
test compares each compact input to the fully spelled native values on both
dialects, requires identical inflated descriptor bytes, and rejects explicit
invalid/empty values. Red result: missing ReturnValuesReuse was the first
failure, `no code for ReturnValuesReuse ""`. The complete compact Document
also refused first at NumberType; merely giving that enum a fallback would
leave many incorrect/absent properties unaccounted for.

The existing native physical-schema and service-cache comparison remains
independent. This work does not admit an unmeasured managed-form default or
claim that every compact metadata family has been covered.
