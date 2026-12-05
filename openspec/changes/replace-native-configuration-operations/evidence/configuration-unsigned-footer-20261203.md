# Native Configuration descriptor footer on repeated import

## Observations

The native `config import` of a complete generated configuration changes the
opaque unsigned footer of the Configuration descriptor. The ten independent
frozen native stages cover five transitions on each of 8.3.27.2214 and
8.5.1.1529 (same source, edited Help page, changed synonym, removed language
page, removed Help). Every complete descriptor prefix before the footer is
identical to the preceding applied descriptor. The native references
successfully applied their stages. The root footer is exactly
`{{1,"",""},{<signed decimal i32>}}`; the observed stamps are positive and
negative and change between imports. The XML compiler uses the established
bare unsigned footer `{{0,"",""}}`.

The old format-proof rule admits a single captured integer as a global
filler. This is insufficient for real native repeated imports and grants that
integer's shape an unnecessarily broad scope. On the native File references,
the shared own apply check rejected the Configuration descriptor with
`row-format-unproven` at brace path `10/1/0`, before the actual HelpSearch
publication could be compared.

The root layout now classifies only the two exact unsigned footer shapes and
the apply checker allows an attached or refreshed stamp only on a recognized
Configuration descriptor envelope. It still checks every other member with
the existing format-upgrade proof. New footer admission also requires complete
brace framing. No other kind, nested fragment, nonempty signature string,
quoted or out-of-range integer is admitted by the footer rule; the generic
captured-integer filler is removed. The staged bytes are preserved, with no
footer rewriting during apply.

## Evidence

- Native root-pair audit, 10/10 complete prefix equality and different native
  signed stamps between active and staged rows, receipt SHA-256
  `f0044a78b7e856084793636ca98b296e1f50474d34cf27edd0dc420a9cb3563b`.
- Immutable native reference manifests on 27/85 respectively
  `3d96540cc168bd30714e9b85a629d747598368c376dc6107fbdcb087b6beb583`,
  `53b7c1b6941446e7d1eabe9bed00486700f435143491de7cf9c9a97986258c87`.
- Failing-first focused test
  `cargo test --locked -p ibcmd-apply-check the_native_unsigned_configuration_footer_is_volatile_only_at_the_root`
  initially failed at `8.3.27: bare native import`, RED log SHA-256
  `c7d333af65f7b03412051c141aba1a70e3c48e8f687b3a165f834abda36d675e`.
  The additional raw framing control failed at `8.3.27: accepted incomplete stamp framing`,
  RED log SHA-256 `018167d9283d6f66dedbcaa62b86f68128198a173beea43c9887da9f335a7d70`.
- Complete `cargo test --locked -p ibcmd-apply-check` passed 130, failed 0,
  6 existing ignored lab tests. The new permanent test runs the bare/stamped
  and stamped/stamped transitions and negative cases on compiled minimal
  Configuration descriptors of both target editions, including `i32` bounds,
  reversed direction, changed identity and malformed structure/representation.
- `cargo test --locked -p ibcmd-schema -p ibcmd-metadata-model --lib` passed
  137 and 96 tests, respectively, with the pinned public fixture submodule
  initialized. `cargo clippy --locked -p ibcmd-apply-check -p ibcmd-schema
  -p ibcmd-metadata-model --all-targets -- -D warnings` passed. The physical
  adapter guard passed with the unchanged baseline: the remaining WebSocket
  client class in the format fillers uses its existing schema-owned identity.
- A read-only replay linked against the freshly built metadata-model library
  and the production format proof verified 10/10 genuine native root pairs.
  Each entire brace prefix matched, both frames parsed strictly, and the
  proof reported exactly one Configuration footer refresh with every other
  upgrade statistic zero. Replay receipt SHA-256
  `90c0c1fd8d0e61add56c87436b661453cc8a56361aa4db3c62a8c82f8b982517`,
  probe source `28e1752d2408390005fe48d9ca77305e56b0e292d9be3bc8d576ad8696d016f7`,
  executable `d405657104a18386edc54bed5455af12c3a8c4e47fb5252cf650eb6f0691e031`.

This is a precise raw descriptor format-proof result. It removes the observed
root footer blocker from complete repeat imports; full ConfigSave application,
registry updates, backend publication and other stage changes still require
their own full-cycle acceptance evidence.
