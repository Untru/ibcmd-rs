# Retained managed Form lifecycle — 2026-12-04

Scope: separately owned managed Form descriptors and bodies of a retained
Catalog or Document. Add/remove the child, change the body (including
absence), update its typed descriptor fields and the retained owner's
default/auxiliary Form references. This is not a general structural/schema
change or a claim for other Form-bearing families.

Implementation commit: `1e6c6c4a0342e2095093003529796eaa59d80aac`.
Exact candidate build-info: package ibcmd-rs 0.9.0, same full commit,
`dirty=false`; debug profile build with `--locked --no-default-features`.
Executable SHA256:
`1aaa983b66a818d3217acc94ba160a4d38bbf992083664a34554c4292600c960`.

## Permanent tests

The failing-first public File test against the merge base
`7d439c20393f22e94d498aa27a89f2e7b475d37e` generated a canonical Catalog and
Document, imported the edited sources successfully, then failed with S1
(the conservative gate refused descriptors; the restructuring check named
no change) on apply. The staged File image remained unchanged. The retained
owner reference-only edit independently failed strict XML import readback.
Both are now tested through the public CLI, not a private writer shortcut.

| Command / check | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::existing_file_owned_managed_form_membership_on_both_exact_profiles` | 1 passed, 18 directed stages across 8.3.27.2214 and 8.5.1.1529 |
| `cargo test --locked -p ibcmd-config-apply --lib owned_managed_form` | 2 passed (14 directed SQL plan/binder cases across both profiles) |
| `cargo test --locked -p ibcmd-config-apply --lib portable::check::embedded_service_tests::retained_cf_nil_embedded_services_bind_physical_preimages_without_new_file_admission` | 1 passed (positive and stale/missing/nonnull/staged/malformed controls) |
| Complete `ibcmd-config-apply` unit test executable (same implementation) | 367 passed, 0 failed, 15 ignored live-service tests |
| `cargo fmt --all -- --check` and physical adapter policy | pass; 465 baseline entries retained and 2 new zero-occurrence registrations |
| `openspec validate replace-native-configuration-operations --strict --no-interactive` | valid |

Public File operations use an empty PATH; source export is exact apart from
derived ConfigDumpInfo. Application table definitions/rows and DBNames are
unchanged; Registry, HelpProps and Synonyms are checked against independently
derived complete images, including inverse. ConfigSave empties; repeat apply
does not change the File image. Negative engine and SQL tests require exact
selected service/cache preimages, reject malformed managed body framing,
cross-owner references and unrelated owner edits. The shared SQL planner is
tested with these paths, not an assertion of an actual SQL execution.

## Immutable physical parity evidence (historical references only)

Native reference manifests captured before the native-source-I/O restriction
are recorded here solely as immutable input evidence; no fresh native source
operation was used in the candidate proof.

| Reference | SHA256 |
| --- | --- |
| 27/1529 existing Catalog/Document Form lifecycle | `aea02867fac0e343bb5584dec3bddb5eacc5df63fdd2b72c7997a4172a3dd11e` |
| 27 separate remove and CF inverse | `ea888cb166fd4fedd4eb66487c21b089283601c71569ad06cfb108baa4a891e1` |
| 27 native executable | `11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b` |
| 1529 native executable | `4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20` |
| Offline projection comparison script | `92a6fc6e56e98b5ce5d43a68cdb3f10a56596dd407796478439156ac617f546f` |
| Own-only frozen-stage replay script | `154dae174200fe5fef8db075ffaff702bcb981ba7b606ef889a31eb301074898` |
| Exact sealed candidate replay manifest | `f0b97d539fd5de713a91c77b628e471fcbff7f0a44b85e69ddbc5adef8f07421` |

The read-only pure projection matches all three inflated cache payloads in 12
of 12 reference transitions. The sealed product applies 12 of 12 disposable
copies of the exact staged File images:

| Platform | Existing transitions | Result |
| --- | --- | --- |
| 8.3.27.2214 | add, edit, restore, remove body, remove Form, CF restore body | 6/6 |
| 8.5.1.1529 | add, edit, restore, remove body, restore body, remove Form | 6/6 |

Each matches the frozen native active logical CONFIG and every inflated `.si`
payload; application table rows/definitions and packed DBNames match both
preimage and reference. ConfigSave empties, repeat apply is byte-exact no-op,
and opaque `.ui` rows retain their own locked preimage (native-generated
opaque UI differs; no reproduction of unknown volatile payload is claimed).
Compression changes are allowed only where exact inflated content matches.
No raw database, source, blob or path is included here.

The historical 27 native XML import of a bodyless-to-managed transition
refused with a stream-format error. The separate native 27 CF inverse was
successful and its precise nil version-map embedded service identity semantics
are supported; the own public CLI also completes the typed XML inverse. No
native source-I/O action is required or used by the implementation.

## Actual platform-free PostgreSQL lifecycle

On each exact profile a separately owned disposable SQL database was
initialized, loaded, applied, edited, exported and inverted solely with the
sealed candidate. The PostgreSQL cluster identity, fresh database identity
and zero clients before cleanup were checked; each owned database was dropped
and its absence verified. No platform executable or native source I/O was
used. The File canonical source for each state was exported by the same own
candidate from a disposable copy of a manifest-bound historical synthetic
File image; this is an own cross-backend source roundtrip, not an independent
native SQL XML oracle. Three expected cache payloads are independently
read from those immutable native File censuses.

| Platform | Result | Per-profile receipt SHA256 |
| --- | --- | --- |
| 8.3.27.2214 | 7/7 states (first, add, edit, restore, bodyless, CF-derived body restore, remove) | `2d6e68ca7e46c82acc7bea4ec02e0a8f3dde0637c4471eb3c864308e33bc7eda` |
| 8.5.1.1529 | 7/7 states (same sequence, including XML-derived body restore) | `d9d402c79f066a74b039f1b78a3a3e882aba1f6b011562987af18d043d858f73` |

Aggregate manifest SHA256:
`18891905f6321b91760f2f11892b31d3a68a42805e67a78fca6b1e37b25dbb4b`.
Executed runner SHA256:
`2c55ad33e8d21add991134adfc8be1e33acd3eddf4a3c697081190804a00e781`.
All 14 source exports are exact to their complete own canonical File trees
apart from derived ConfigDumpInfo; all 42 inflated Registry, HelpProps and
Synonyms comparisons match the historical reference cache content.
Each existing import changes only ConfigSave, and apply leaves application
data, physical table/index/column definitions and DBNames unchanged. Every
stage empties; repeat leaves every captured table row and catalog unchanged.
The original and final XML and all three inflated caches are exact inverses;
frozen source images and censuses retain their recorded hashes. Both live
runs enforce the 20 GiB SQL laboratory reserve and own target custody.

Replay entry points: `tools/replay-existing-owned-forms-file.py` (dry-run
by default, verifies every frozen donor identity) and
`tools/own-owned-form-pg-lifecycle.py` (dry-run by default, requires the
reviewed sibling SQL custody helpers). Each requires the full build commit,
sealed executable hash, and explicit `--execute --confirm-owned-targets` for
disposable operations. They contain no platform execution path. These
tracked copies normalize the custody helper location and tighten the frozen
File preflight; the executed earlier runner hashes are retained above.

Remaining scope: actual MSSQL roundtrip (shared SQL plan proven), other
retained Form-bearing owner families, ordinary/opaque or unsupported Form
body layouts, unknown owner/reference/registry variants. Unknown states are
refused before publication; no universal claim is made.
