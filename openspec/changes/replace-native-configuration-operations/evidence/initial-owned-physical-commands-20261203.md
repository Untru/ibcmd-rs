# Initial physical owner commands (#817)

The complete frozen Coverage snapshots on both target builds and both
process locales contain two separately **inline** Catalog command records,
including a real standard-picture reference and a native orphan-picture
sentinel. The command class and owner identities are present in si registry,
the flags are (0,0), and each command's typed properties are in the
E05C0074 service row. The full native command row has SHA-256
`84ecfa4717a381280e51face991674aa0eb3e080b60204149b212f3d93f4c5cf`
on all four snapshots. The existing Catalog/Document physical planner
refused the nonempty command collection instead of consuming its measured
service effects.

Two new small clean-room File controls from pinned public fixture commit
`5c77f42be7cf67ea5dace3d57ed7fff27e42cf00` independently create/import/apply
one root CommonCommand, one CommandGroup, owner-inline Catalog, Document,
and InformationRegister commands, and a declared Document command module.
The five command-property owners have deliberately colliding first GUID
words (without bucket growth). Native output is identically 5,4,3,1,2
in the E05C map, proving insertion root CommonCommand, CommandGroup,
Catalog.Command, Document.Command, InformationRegister.Command. The two
physical owners use their respective schema classes and the same measured
owner command wrapper. The module row is `.2`, staged and promoted
unchanged, with no additional physical relation.

| Platform | Staged/applied File sizes | Native control manifest SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | 3,473,408 / 3,743,744 bytes | `e7d7c5c80023d8ce8c99d2ce710de4485919325a526d26d1abf09205dff694a8` |
| 8.5.1.1529 | 3,473,408 / 3,743,744 bytes | `f606377f2c86d457e19fc685818093dd997fbe9ec15af196ccbd6b71bb868122` |

The complete control command-property row SHA-256 on both:
`05f1ac7ce6fbe7b0d87dd0207aeff0c4359e574bbdd32df27fad34f6f4bf610e`.
The native control manifests retain source inventory, native executable
and reader hashes, all staged/applied storage snapshots, CF, 16 SI and
physical readback. Every per-manifest artifact hash was verified read-only.

## Implementation and tests

The shared descriptor schema exposes a complete validated Commands
collection, without new numeric slot selections. The existing closed
descriptor compiler rebuilds and compares each entire inline collection
before its typed owner records/properties are admitted. The root inline
command property decoder reuses the existing verified command codec and
group/picture/type checks. A globally unique identity plus owner-local
name and the original scoped name graph prove every command's actual
metadata owner. The registry and command cache then consume the decoded
commands at their schema/owner traversal positions. The physical planner
removes only the one precisely matched verified Commands collection;
every unclassified form/template/member collection keeps its separate
admission rule. A module is admitted only through its declared verified
command and checked module codec. The original staged bytes are not
rewritten; there is no metadata-name special case or size limit.

* RED at `73b1c3f79` against base `e4cb68120`:
  `cargo test --locked -p ibcmd-restructure-engine --test bootstrap physical_catalog_document_commands_are_consumed_only_after_owner_cache_proof -- --nocapture`
  refused `the new catalog ... lists collections ... 4fe87c89-...: forms, templates and commands are not built`.
  Log SHA-256 `32b622c6faf1e9191e4ce0c125cd47e49008b80ead878973d96d0db2f8c5b164`.
* GREEN at `fa1200cf9`: both profile catalog fixtures and Document
  command match the native property grammar, same physical schema,
  module route admitted, wrong module owner, modified opaque wrapper field
  and duplicate command identity refused.
* Exact final code `2c58db7cc6cf6b9ab113c07b643020f9f0a5d62e` (last change
  is diagnostic separation only): complete bootstrap harness 181/181
  PASS (`cargo test --locked -p ibcmd-restructure-engine --test bootstrap -- --test-threads=4`).
  Log SHA-256 `620854ab4a19c6a86e42da42efacd8f529d0282ea120864dde101aae8cc6053a`;
  sealed executable SHA-256
  `fd30fe78e2ab8d58f32d54b9d826968e97412e7aabe3ecfd689d0a6a2ca40a17`.
* `cargo test --locked -p ibcmd-restructure --lib -- --test-threads=4`:
  59/59 PASS; log SHA-256
  `baf69b65c279d99ba54c724dd96876649e1ffafcb014f2d7c8aab7921844ed0b`.
* `cargo clippy --locked -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-schema --all-targets -- -D warnings`:
  PASS; log SHA-256 `a92d77aae2bc85c61d6cd4528d67cf7900f04d07c656082996005fd056ec4477`.
* Physical-adapter policy guard PASS, no baseline changes.

The exact linked File comparison reader SHA-256
`b2e33266a20c1c95f0a22aa0d44646c28b2cae06d5062a05d22b3833cb20ecc0`
replays both native mixed control stages with **complete exact** DBNames,
DBSchema, 16/16 SI rows, 3/3 physical relations and 11/11 staged rows
promoted (no CONFIG differences). The two complete replay receipts have
the same SHA-256
`f29aae3734c04f9638ec1d36a0abbb51e4d57be8f3b3bf637ae0a58e21183ea1`.

On all four complete frozen Coverage stages, the exact linked reader
advances past the previously blocking Catalog command collection. The
next remaining failure is unrelated DefinedType resolution in the XDTO
attribute `Mixed`, and all four refusal receipts share SHA-256
`f8c95341ee4b22fe08d281a9930ade67177a1b4837221cbefb5b489692423f66`.
Do not claim full Coverage admission or #817 completion until the next
separate blocker and subsequent whole-stage/backend comparisons pass.
