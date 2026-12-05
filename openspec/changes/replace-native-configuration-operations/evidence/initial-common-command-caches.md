# Initial common command properties and modules

The shared first-apply planner uses a verified, closed CommonCommand descriptor
and the schema-owned service-cache vocabulary. It emits command identity,
tooltip, shortcut, picture, representation, typed parameter pattern and usage,
modifies-data flag and group reference. Command owners precede group owners in
the command properties map's native insertion sequence. A declared command
module is checked by the shared asset verifier and promoted unchanged; it does
not alter the service caches. Unknown or extra descriptor/body fields remain
refused before a plan is returned.

## Independently measured inputs

- The group-plus-command controls on 8.3.27.2214 and 8.5.1.1529 come from the
  same native isolation manifest as the group-only controls, SHA-256
  `87ca22eec852a5d1fafb305372351d2697845501f3861b76f9667420a0613ef8`.
- Separate property controls exercise Text representation, Ctrl+Shift+F5,
  standard-code and CommonPicture references, DocumentRef parameter and both
  non-default main-server settings. Both profiles completed successfully.
- Independent asset controls verify the command module, included command help
  and an explicitly unresolved picture UUID on both profiles (manifest
  `6df415f01d47a25c391d036027832455f57e69584d1ff78148b752bb6525ca0a`). The
  unresolved picture is valid native input; the exact UUID is preserved, in
  place of the earlier overly strict group-picture refusal. Included command
  help changes HelpProps and is not yet admitted by this component.
- In contrast, native import refuses an unresolved command group UUID before
  apply, independently on both profiles (failure manifests
  `459f62d59be3cf7025e0537925958cd4006565e007e56bad978e8d34b18231d7` and
  `066f8eeba223def240ddabafef7d82dea3a32f929fa97ad90506457f3add14cb`). The
  planner refuses that input rather than treating it as a valid picture-like
  fallback.

## Recompiled exact replay

All valid inputs below match raw schema, complete DBNames, actual published
DBNames/version transition, promoted CONFIG, sixteen inflated service rows
and absence of generated records.

| Native control | SI rows exact | SHA-256 of complete replay |
| --- | ---: | --- |
| Commands, 27 | 16 | `c08b0499f18b3861027eff05f8467572a51a1b6b73d55666ea82fd97a13e971e` |
| Commands, 85 | 16 | `59095c1a6120bf64cc30e9e07c411d81909df3470dd966cb330c9668606e811d` |
| Additional properties, both | 32 | `e82c2838bac3556e61a38b2612593ee7cfbd14e141e7f2a63f0a722262d4fe69` |
| Command module, 27 | 16 | `93a6d098c5fd744e031a9b84c5b8ee35cdc9e0f197bf31704fda21beeac476dc` |
| Command module, 85 | 16 | `37d7b150e0bc54dfb8a746d4438fb224130e70715eef4a408310cfe4d2fb613` |
| Opaque group picture, 27 | 16 | `30678a9b9c001418201b9d58e67e470e3f64885fbf7d15b04a388f874503b1d1` |
| Opaque group picture, 85 | 16 | `99bb50eeacba4158a56bacca3af3e0317f7a7f9eb87e223833338885621db5ac` |

The newly linked replay helper reproduces the previous seven report hashes
exactly: four group cases and fourteen generated-type cases, 288 SI rows.
The original malformed native versions count remains refused. Across the
26 valid controls all 416 SI rows and the other publication facts match.
These are planner replays from independent native snapshots, not new
complete candidate CLI cycles.

Permanent tests cover the unsupported command family (RED before admitting
it), valid opaque group picture (RED under the old refusal), nonexistent
command group (RED under the initial admission), module ownership and corrupt
module data. Final bootstrap suite: 72 PASS, SHA-256
`df21b4acfa01f91c8ba3821a4110ee1cb0048c9dabfffb491b2a5495f8d6749c`.
Affected library suites: 463 PASS, one pre-existing opt-in ignore, SHA-256
`991732a9d9df7ab5d464c25d84ddeDB430229fba85ed2f36eeeb7760875a8e73`.
Final all-target Clippy passes, SHA-256
`6904fd73807b71685f52ae2d23995e8a1a9db4e2dacb8a73b2ec6a4d93701518`;
physical-adapter policy and pinned strict OpenSpec also pass. The policy
delta removes the obsolete picture rejection occurrence and adds the new
command component with zero occurrences; object/class identity and opaque
reference spelling are taken from schema-owned constants.

Command help and interface assets, filters and external data sources remain
open. This is not full first-apply or #817 acceptance.

## Explicit command parameter TypeId

A review raised the distinction between unresolved named dependencies and
opaque UUIDs. Separate native create/import/apply controls on both profiles
proved that `v8:TypeId` with a valid, explicitly unrepresented UUID is a
supported input. Both native command-property caches preserve the UUID in
property 5's typed Pattern; the other fifteen SI rows remain unchanged.
Native manifests: 27
`9f8162d15f6862ffe616d10feae5bf6ae0a3f12664e5f871e12d303285a3faa5`, 85
`d05f47087156d9bc5dc817b04ad3d2b8828bf609a2fb0fd4a2cbdfdc6e9d608e`.
The actual complete replay receipts are
`9bfb06eca29fd0d2d8ed8458345888a63dafd5bb5be57c765149672511ee9673` and
`85646bc5f5d289f4b02bc08feee05bde42aca78030953126027c1df522087257`.

The permanent native cache hash test also exposed admission of malformed
type identity text (RED SHA-256
`ec157f08e4bc18212d911dc23215de173a68ce3711c7c2e1d77f39bbe5226720`).
Explicit TypeId now requires valid UUID spelling and syntax, not resolution
to a current owner. The named-type resolver is unchanged. Final bootstrap
73 PASS (`d9a888829dd122810d62eed03d5bd29ace70fab7a1920bf20af9f2f10722f3cf`),
all-target engine Clippy passes
(`7c9c437b1a4b8d9b05cbdf869d7e81d5484978cef332fc8af0b3f555749d3f87`),
format and the policy guard pass with no added fingerprint. Recompiled
frozen read-only replay SHA-256
`2523d39a43275027ca0b3c12d7933cd079e33ce03451f191dd3a726c7fdce4a5`
reproduced all sixteen report sets, 28 valid cases and 448 exact SI rows;
the original malformed native count remains refused.
