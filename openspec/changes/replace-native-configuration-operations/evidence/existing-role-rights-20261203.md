# Existing Role Rights body publication

## Scope and failing-first proof

The existing apply-check already classifies a retained Role's Rights body as
copy-only. Its portable row provider nevertheless refused every changed body
with the diagnostic `copy body Rights requires its typed payload admission`.
The new compact generated Role/Catalog control reproduced that refusal on
`4d15add47d3d60ef70585e7712268e8d7ed6f0af` (red log SHA-256
`29F1C6ECF856976B87BDBF52C6BEE0D49E29C636B809B4255F3660C230ACCD75`).
Historical native restructuring-check evidence already includes a retained
Role right changing from true to false without a structural change
([validation, scenario 9](../../../../docs/apply/evidence/restructuring-check/validation.md)).

`dc4d491b8d5555f6d04a217ce0e743dfcccca6c5` reuses the native first-publication
Rights codec on the closed active and effective metadata inventories. Actual
root membership establishes the Role's identity; the same declared objects,
owned descriptors, inline child graph and typed field identities establish
the target references. The operation-local proof never reopens an XML file
or executes role conditions. It consumes the entire raw deflate frame and
validates the stored body without recompiling it.

`cfbf918f1976bed5010856b6280bad71f1629c65` extends this proof to the established
ordinary MSSQL exclusive route. It selects the exact Rights names derived
from active and effective root metadata, reads their ConfigSave parts and
only the necessary active preimages, and binds both selected presences and
absences in the existing transaction guard. A changed body must have a
distinct nonnil version; a changed version cannot omit its staged body.
The unchanged raw body shortcut needs no full Role graph decode. Dynamic
Help selection, separate structural routes and restricted platform capability
scopes are not widened.

## Independent native controls

Reused the frozen native **first-apply** ordinary Rights and extended
restriction controls described in [initial Role](initial-role-first-apply-20261202.md).
Each pair has 46/46 source files; only `Rights.xml` differs. Both contain
the same declared Role and target graph. The read-only example
`existing_role_rights_oracle` validates both native bodies against both
actual native descriptor inventories (4/4 per profile), rejects unknown
owner and trailing-frame changes (4/4 per profile), and confirms the
unchanged 16 SI payloads and DBNames in the native pair.

| Profile | Ordinary native snapshot SHA-256 | Extended native snapshot SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | `f51579b380e0191704cd2cc7c70404da30e2bcd0002b832e800694fcba1f095e` | `fd0447e77913da54366fea76f8200a3a4980c93dfa5e70f48f90794f9d9cd44e` |
| 8.5.1.1529 | `7156f6d82f89238ff8ecfccf5a4388c8350ec495eb617a0895bfee717601e14f` | `ebf7e382ae3e1c786df62b10da046908c3b003b75233c4b9389528560fb59a7a` |

Original manifest SHA-256 values remain
`FFE301D03A7B96CC4FAE7BAF14B7F43CBB329142929A3C5F39B4FD5FA8668B02`
and `15C2D024253AF03949DCDF363629BE62013203A5473FDA34EE6EDAF4CFE9CB7F`.
Read-only replay logs SHA-256
`32B386E5BBF56A5AAAEB9D3BDA672887C266B634970E33027EBB38F3DF60B8EF`
and `9CDC43EB83CF88CB2EA68F903425039AC39A815B3B7C09145CB6FFD757E3B2CE`.
These are independent initial-publication controls, **not** two newly
measured native existing-apply transitions. They prove the actual grammar,
identity binding and observed cache payload invariance between the controls.

## Verification

The generated regression tests exercise both profiles:

- complete and partial staged Rights changes, unchanged source fingerprints;
- absent target, missing or malformed active body, and trailing compressed
  data refusal;
- exact SQL selection names (the Catalog's matching suffix is not a Role),
  version-only drift, missing staged body, same-version changed payload,
  missing active body and unchanged body acceptance;
- complete shared `plan_change` output: the staged body is promoted exactly,
  ConfigSave emptied, DBSchema and SchemaStorage unchanged, no created
  tables, unchanged sixteen SI and DBNames payloads, renewed SI epoch, and
  retained unrelated Config rows.

| Command | Result | Log SHA-256 |
| --- | --- | --- |
| `cargo test --locked -p ibcmd-config-apply --lib role_tests` | 2 passed; both profiles each | `28D2283C5FFF1BE7686581FD3E4FC1B2CB9B973F631F375594587B9A7B6DB039` |
| `cargo test --locked -p ibcmd-config-apply --test first_publication` | 4 passed, 1 explicit native-manifest test ignored | `65030DF5635125C9D160EC3C20FEFB2AA9D6D3D673B46E7F028F29F01F1487B3` |
| `cargo test --locked -p ibcmd-config-apply --lib` | 322 passed, 13 existing explicit tests ignored | `48859DAF0BF475AF7B30F38A546CF45DCF2DA651A0550984A2297292BEC621EF` |
| `cargo test --locked -p ibcmd-restructure-engine --lib` | 195 passed, 1 existing explicit test ignored | `B951B5D6464A5376D3440D36A55FC4056BC046F7AB51273ED285C8927217AB12` |
| `cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings` | passed | `5DC3735F04FF76AA848200BA73F11EFDA4A7C9F1A8816E92A19CDF45F09BE42F` |

Physical-adapter policy passes with the unchanged baseline. No native
process, SQL write or new native cache was needed for the above evidence.
The paired source trees permit a subsequent live own-runtime comparison
by importing the ordinary fixture and then its restriction-only revision.
Fresh exact-sealed CLI/File, PostgreSQL and MSSQL execution remains a
separate acceptance step. Existing Role creation/removal, mixed structural
Role changes, extension Roles and associated user-security assignment
lifecycles have not been proved here and remain open under #817.
