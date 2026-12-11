# Own deletion of an existing ordinary local extension — #914

Clean-room before/after measurements on native 8.3.27.2214 and 8.5.1.1529
(`infobase config extension delete --name=<name>`) establish that deleting an
existing ordinary local extension with no own physical tables modifies only:

1. `_ExtensionsInfo`: removes the single row matching the selected extension's
   physical `_IDRRef`, leaving every remaining peer extension row byte-identical
   (including `_ExtOrder` and `_Version`).
2. `ConfigCASSave`: removes only rows belonging to the deleted extension's
   canonical namespace prefix `<physical_id_uuid>__*`, when prepared stage rows
   exist.

`ConfigCAS`, main configuration (`Config`, `ConfigSave`), `DBSchema`,
`SchemaStorage`, `Params`, `Files`, and all remaining peer extensions remain
untouched. No CAS garbage collection, opaque security/licensing state, or
vendor record is guessed or altered.

## Safety boundary

Before issuing any write, all three backends (File, PostgreSQL, SQL Server)
verify under their held exclusive lock/transaction:

- Settled ordinary main configuration (`ConfigSave`, `_ExtensionsInfoNGS`,
  `_ExtensionsRestruct`, `_ExtensionsRestructNGS` empty; `SchemaStorage` idle
  matching `DBSchema`; no dynamic markers).
- Complete ordinary local `_ExtensionsInfo` registry census (empty master node,
  `Infobase` scope, valid epoch/envelope on every row).
- Absence of extension-owned physical storage or scheduled-job namespaces in
  `Params` (`DBNames-Ext-<prefix>`, `<prefix>__*`, or scheduled-job service
  group matching `<prefix>`). Extensions with own physical tables refuse before
  any write.
- Valid active CAS graph (`verify_archive`) when an active digest is present.
- Exact postimage verification before commit (`after == before_without_selected`
  and zero remaining `<prefix>__*` rows in `ConfigCASSave`).
