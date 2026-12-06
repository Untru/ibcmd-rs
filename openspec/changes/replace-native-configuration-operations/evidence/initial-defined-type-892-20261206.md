# First-publication DefinedType domains — #892

Base `b9d518fe8a8c800d208b07d6a3b5944ee430fd4c` includes the reviewed
Catalog/Document inline-member and static registry combination (#886/#888).
Production `28537df8152e3c3e9cd1d8e432e85cf5374b58f7`;
`7ccd4c16492a4ff292251407ebfe0a2ed738346d` is the test-only lint correction.
Public fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.

## Native reference contract (existing historical measurements)

- `fe5b03fd3` / `b1f320cd8` /
  `0de3bdc82`: fourteen valid complete native generated-family stages
  matched CONFIG, DBNames, DBSchema and all 16 SI, including the separately
  isolated family/profile controls. From the original
  `evidence/initial-generated-type-cache-families.md`: isolated replay
  SHA-256 `870b67381f96a91b4e0f9d6c6f052f45d08ca46f999bb78c4fa408673a2fd003`.
  DefinedType-only reserves the constants name but does not allocate an
  application table. This increment takes only the DefinedType subset, not
  SettingsStorage or WSReference.
- `8427b8aa7` / `cabe8cdf8` / `9b571a4cd`: same resolved domain
  for XDTO and physical fields, without flattening the alias identity in
  stored configuration or TypeSets. Native mixed domain is nillable,
  single primitive and reference domains remain typed. Historical XDTO
  row digests on both locales: 27
  `50ea84b149151b118b00db21304dcf991b3f8efa9899e026af3b44a93d503b1c`,
  85 `a27ac53d21c60bf5ea74536f6b120a9a7e5f6e68df08271fc1f6b34c32498979`.
  Historical native initial import refused nested DefinedType definitions
  on both requested profiles (manifests
  `1b930fa39d9892140fc69928486603cb97fb742c11a1ff3653385d73ef45c37e`,
  `e30df339fc9819b942f3ec60013981a8adc3c554aeddc23125799a261b4c6696`).
  General already-represented acyclic graph lowering is separate and has
  no artificial depth cap.
- `b5953040f` / `48dfaf952` establishes native HelpProps property 24
  forward occurrences and 23 reverse occurrences (Catalog then Document
  among the ordinary physical families). Attribute/owner and
  section-attribute/section/owner order, repeated ancestor references and
  hash-ordered global key lists matter. Original both-profile HelpProps
  frozen digests:
  `f5f0279392a1ee665d433afceaad136140f0583bda97e48504698b79f558d63e`,
  `020e483bd621668c3f77ad0198fdd8f53f490cc19753bac04b6a8216d61b812b`
  (historical `evidence/initial-physical-help-dependencies-20261203.md`).
  Recover that physical declared-use subset, not unrelated cache families.

These are historical native observations, not fresh native calls or
complete raw-stage replays on this branch.

## Test-first and current verification

- Base combined `static_registry_and_physical_owner_members_compose_in_one_native_preorder`
  PASS before editing (both internal profiles).
- RED `14bb8600c65ffa9157eacab2e28831250d6caaca`: all four standalone/
  mixed profile cases failed with `first-application schema/service
  generation for DefinedType is not implemented`. A 64-node graph also
  failed `defined types nest deeper than 8 levels`. Both now pass.
- Separate HelpProps RED after initial domain implementation: actual
  7 vs expected 20 keys, `native declared-use HelpProps key census`.
  The corrected test checks the whole native occurrence/key inventory and
  ordered payload for both profiles, not a generated approximate reference.
- The closed descriptor proof requires full stored AST equality, exact
  owner/name/generated identities, direct represented domains and no
  unclassified auxiliary body. Type/value IDs cannot alias builtin or
  global TypeSets identities. Tests reject cyclic, unbound and auxiliary
  patterns even if unconsumed. Already represented deep graph tests verify
  physical/XDTO lowering, repeated descendants, case spelling and cycle
  refusal.
- Current standalone primitive and mixed four-definition tests bind the
  exact TypeIndex entry/order, TypeSets declaration/order, registry and all
  13 other SI payloads. Standalone DBNames is actually emitted to Params
  when the counter advances even though no tables are created (an omitted
  publication in the old historical planner); the version row is emitted.
  Mixed physical control preserves DBNames, schema and tables. Own
  Catalog/Document aliases in own and section fields have the same resolved
  physical and XDTO domains as direct declarations; 15 SI payloads are
  identical, only the exact declared-use HelpProps changes.
- Portable plan test `first_publication_defined_type_domains_share_identical_backend_semantics`:
  5 tiny cases x two profiles x File/PostgreSQL/SQL Server clocks, exact
  shared schema/DBNames/all 16 SI for each logical case across clocks; held
  source fingerprint drift rejected, original source and unrelated Params/
  Files unchanged. No SQL connection was opened.

### Actual File CLI (without native executables)

`cargo test --locked -p ibcmd-rs --test integration --no-default-features
file_infobase::own_file_first_apply_publishes_defined_types_and_alias_members_on_both_profiles -- --exact`
PASS on final production behavior (1 test, eight internal cases, 13.51s).
The first attempt correctly refused a synthetic fixture whose arbitrarily
rekeyed Catalog reference identities changed canonical mixed Type order.
Retain the pinned public generated identities in the simple Catalog
descriptor shape, and keep the measured mixed empty string FillValue.
No verification was disabled.

| Per platform | Cases | Created application tables |
| --- | ---: | ---: |
| 8.3.27.2214 | standalone / mixed / direct members / alias members | 0 / 6 / 8 / 8 |
| 8.5.1.1529 | standalone / mixed / direct members / alias members | 0 / 6 / 8 / 8 |

Fresh own create, verified XML import, staged export, apply, active export
and repeat in every case with empty PATH and isolated settings. All active
rows and 16 SI+DBNames match the typed publication, all created empty
physical relations/indexes verify, staged/active XML trees match except
ConfigDumpInfo, alias TypeSet references remain in exported XML, backup is
the exact preapply image and repeat leaves both image and backup unchanged.
Working-tree File binary SHA-256
`1e0d6c6432b9fb2b444ac4f55b075ea1061d04453c8a24a5d5f7a38d525ff2bb`;
integration harness
`66618d9d5aac30deea3c6b58f82877dba0c6ff6450d33de22a2edb67096d6bdc`.
The code commit was made after this successful run; only test-only graph/
lint additions, formatting and documentation followed it. The integrated
final gate must build its exact candidate independently.

### Final scoped gates

| Command | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-restructure-engine --lib --test bootstrap` | 166 lib + 39 bootstrap PASS; three existing native-snapshot tests ignored |
| `cargo test --locked -p ibcmd-config-apply --test first_publication` | 7 PASS |
| `cargo test --locked -p ibcmd-restructure -p ibcmd-schema -p ibcmd-config-apply --lib` | 438 PASS (241 apply, 61 restructure, 136 schema) |
| `cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-restructure -p ibcmd-schema -p ibcmd-config-apply --all-targets -- -D warnings` | PASS |
| `cargo xtask affected --base b9d518fe8` | PASS; four crates, root File suite, final integrated CI required |
| `cargo fmt --all --check`; `git diff b9d518fe8..HEAD --check` | PASS |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | PASS |
| `pwsh -NoProfile -File tools/validate-physical-adapter-policy.ps1 -SelfTest` | PASS; zero scratch leftovers |

The standalone full policy guard encounters the already present #890
`name-special-case` fingerprint
`a8a9aee47a79f66a0fdafb4b63f7231b67b4fbbc304c34310d25692251a2c27d`
in untouched `crates/ibcmd-dump/src/mssql_dump/postgres_infobase.rs`
(same exact blob `c17a70721bea6a722ae160e408f3650c91da3af5` on the base).
The complete scanner inventory of this candidate has precisely that excess,
no new occurrences on changed paths. All original 370 baseline records
remain identical; only two new empty path records were added. Resolve the
inherited fingerprint on the integration branch, not by adding allowances.

## Remaining acceptance and custody

No new external dependency, native platform process or live SQL connection.
The change does not synthesize application records, licensing, security or
instance state.
Actual SQL create/apply, other metadata families, native-valid domains
not yet represented by the existing shared type lowerer, retained
generations and full configuration acceptance remain separate #817 work.
Full integrated CI and independent review remain mandatory.

Only a unique worktree, target, and automatically dropped File test scratch
were used on F:. Pinned public subset: 53 XML files, 117,294 bytes.
Both actual File runs (including failure), their databases, backups,
exports and isolated settings cleaned by Drop; both unique temporary roots
verified absent. Policy SelfTest ran within the owned build target and left
zero matching scratch directories. No user infobase touched. The build cache
was retained solely for the immediately successive RED/green/lint tests and
was cleaned before handoff.

| Owned resource | Size / status |
| --- | --- |
| `F:/ibcmd-892-defined-type-first-tmp` | Per-cycle disposable databases, exports and settings; both runs cleaned; exact path absent |
| `F:/ibcmd-892-defined-type-first-policy-tmp` | Not created (tool refused the optional outer-directory cleanup command); exact path absent; SelfTest instead used its existing internally cleaned scratch under the owned target |
| `F:/ibcmd-892-defined-type-first-target` | 3,868 files / 2,822,642,272 bytes; no reparse points, no active own compilation; `cargo clean --target-dir ...` succeeded, exact path absent |
| `F:/ibcmd-892-defined-type-first` | 6,247 files / 105,056,252 bytes measured before receipt append; no reparse points. Remove the exact owned worktree after committing this receipt; durable evidence is in Git. |

F: free at start 248,692,400,128 bytes; immediately before target cleanup
254,029,422,592 and after 256,553,459,712. C: free before/after that cleanup
34,265,210,880 / 34,264,813,568 bytes (no agent-owned C scratch); disk space
also varies due to other agents' independent concurrent builds. No
database, full corpus copy, cache or native artifact is retained.

Integrated review regression `9c9f13605`: a three-field defined-type
consumer reference was wrongly admitted on Platform83, while 43 other
bootstrap tests passed. `b199dea15` now rejects the unrepresented tail both
before alias expansion and at dependence extraction, preserving known
two-field references. Integrated `81ebd44c3` passed all 44 bootstrap tests
(including both-profile Enumeration/DefinedType/static/member composition)
and 169 engine unit tests (3 established ignores). Both owned temporary
roots were empty and removed after RED/GREEN; their absence was verified.
