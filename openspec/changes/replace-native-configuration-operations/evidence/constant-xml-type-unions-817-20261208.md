# Mixed Constant type unions in XML (#817)

The scoped transfer uses the mixed Constant codec case from archived
`2b7eef59e6eb3ac62aa19ee94126f9680b94c96a`. The Constant codec retains
scalar sequence and repeated bare references on XML 2.20 and 2.21. One
Number, String or Date qualifier group belongs to one primitive of that kind.
The renderer writes the scalar sequence before Number, String and Date
qualifiers. An external TypeId remains valid as a standalone member.

The test-only source `2a28f32ddf80436b6f447f0b880fe2d782d7f5d6` reproduced
`InvalidModel { field: "Type" }` when encoding the previously refused mixed
declaration. The focused suite reported 12 passed and one failed. The RED log
SHA-256 is `951903F2DD37645D7B9E73F8F728B2AE2606CCBB62EC9D5EA816102361883099`.

On source `f3bd0b0b16cce64abdc58d8418dddf4aa787d24c`,
`cargo test --locked -p ibcmd-xml metadata::constant::` passed 13 tests.
It covered the primitive/reference roundtrip and exact qualifier order on
both profiles, repeated bare references, missing or ambiguous qualifier
ownership and mixed TypeId refusal. The GREEN log SHA-256 is
`C7B0D36F5ECA612CA34AF117BB25259CF1E77F1E194D95CBA734AF443D4EE6D3`.

`cargo clippy --locked -p ibcmd-xml --all-targets -- -D warnings`, strict
OpenSpec 1.6.0 and the physical-adapter policy passed. The broader local
crate run reported 389 passed, one ignored and one missing-file failure in
`public_permission_messages_keep_their_functionality_flags` because this
isolated worktree had the public fixture submodule uninitialized. Local
scoped test scratch and the 318.1 MiB build target were removed and verified
absent.

Current shared CF Constant compilation and export already use the general
descriptor type-pattern path. The observed and verified change here is the
Constant XML codec on its supported profiles.
