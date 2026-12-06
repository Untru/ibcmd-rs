# Stored display strings in initial publication

The verified descriptor XML export is a projection of the stored metadata
record. Its localized-string decoder removes one CR before LF; the ordinary
XML reader produces bare LF in that case. Descriptor compilation restores the
native storage spelling, but the initial registry and some presentation
paths used the projected strings directly. Thus complete descriptor roundtrip
validation did not imply complete derived display-cache equality.

This correction uses the existing idempotent `native_text` conversion only
for display strings consumed from the exported XML in initial publication:
generic registry headers, Language/CommonModule, InformationRegister and
AccumulationRegister inline members, the IR owned command header, Sequence
dimensions, DocumentJournal columns, EnumValue headers and CommonForm plus
IR/AR presentations. CommonPicture and CommonTemplate take the existing
schema-checked raw header directly, without an XML text projection. The
generic root header path also covers Constant/FunctionalOption, FilterCriterion,
CommonAttribute, CommonCommand/Group and the admitted registry/generated
families. Already raw `ObjectFacts`, member, owned Form and Template service
facts remain untouched. Constant/Journal presentation and command tooltip
writers already canonicalize display text; the CalculationRegister and
Subsystem protections also remain. No incremental cache method, compiler
format, body codec, policy allowance or dependency was changed.

## Failing-first control

Test-only commit `06f3f8a03ec7bab539019111fd6c3cacc6734ceb` adds
`initial_projected_display_cache_strings_retain_native_line_breaks` using
existing clean-room Coverage and bootstrap source builders. Both profiles
exercise literal LF and physical CRLF source, explicit CR followed by LF,
ampersands and quotes. Assertions compare each root/inline registry synonym
at its actual identity's complete parsed span and each implemented
presentation entry by owner and full value, not just snippets or counts.
The catalog/document raw descriptor controls and already-canonical
Constant/Journal presentations are part of the same regression. IR's complete
member/command cohort and AR's member cohort cover the inline routes.

On the preceding `aafe19ef` production code the final test reproduced **486**
exact display-cache differences (243 per profile, LF mode). Per profile:
201 IR, 6 AR registry, 2 Sequence, 2 Journal registry, 3 EnumValue,
21 CommonForm registry/presentation, 1 Language, 1 CommonModule,
1 CommonPicture, 2 CommonTemplate, 1 Constant and 2 FunctionalOption values.
No raw catalog/document or physical-CRLF control differs. Corrected production
`08cd975cd2995d92df4b60cd9a5d39ccdec16252` passes the exact same test.

The earlier exploratory test case with nonempty AR presentations exposed a
separate existing fail-closed semantic boundary: the initial presentation
class order does not include AccumulationRegister, and the planner refuses
`facbfffe section 1 ... is not an object of a known kind of the root`.
The pinned combined Coverage AR sources have empty presentations. The
correction does not infer this unmeasured initial mixed-family order; the
valid nonempty AR presentation task remains open. No native process/DB writes
or new native scenario was executed for this display correction.

## Verification

Rust 1.95.0, existing separate F worktree and D Cargo target; `CARGO_INCREMENTAL=0`,
debug=0, jobs=2. Exact production scope:

| Command | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap display_strings::initial_projected_display_cache_strings_retain_native_line_breaks -- --exact --nocapture` | RED 486 differences; GREEN 1/1 |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap` | 150/150 |
| `cargo test --locked -p ibcmd-restructure-engine --lib` | 187 passed, 1 historical ignored |
| `cargo test --locked -p ibcmd-metadata-model --lib` | 95/95 |
| `cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-metadata-model --all-targets -- -D warnings` | PASS |
| `cargo xtask affected --base aafe19ef330c806ad9f8d13842625d5f0dfdecf1` (isolated small xtask target) | 11 files, metadata-model and restructure-engine |
| `tools/validate-physical-adapter-policy.ps1`, `git diff --check` | PASS; baseline unchanged |

The standard shared xtask binary initially reported the wrong worktree's 86
files, so that result is not evidence. The isolated xtask build confirmed
the actual 11-file scope. The complete workspace `xtask check`/`ci` remains an
integrated root gate; no redundant root build was run on the shared
disk-reserve-constrained machine.

Immutable local receipts in `F:/ibcmd-autonomy-817`:

| Scope | SHA-256 |
| --- | --- |
| Exploratory existing AR presentation-order refusal | `9f743787d6e56e109d5e4f81fa735a306ec1cdbed74502f317d5ca69f358d2c3` |
| Final genuine RED (`initial-display-strings-red-v3-aafe19ef.log`) | `ad27c24151ffc538ec1b29c8ac986ebadac685a2300affcf1fb9b0cc95bda645` |
| Focused GREEN | `03155e7e1735c0152accb3b820d199d0a0f65c506e29fe87b0b9b5287e3a195d` |
| Full bootstrap | `6276e8e08a1b43e033958be1cc27ff440618b52621b3644ca2f46a364d58b19b` |
| Engine lib | `eeca994efeac257d34b212a2b7980b2e8be719200d559732d1bacd4e3d277003` |
| Metadata model lib | `9026558746254f2a923041cd984bf9b92b8d47aa0c139e55d55dc483acc52481` |
| Clippy | `cb16fc28b0e73dec5f110dc46c4ca96bfe0a3b8a524adfe1dd4feaa0df6234f9` |
| Exact isolated affected | `8e0a15122abacc39b8f78fd927b8d20166c21850219488d24436476f5df13905` |
| Policy | `b40fcc951a5cd09672416afd034906ff4743c8939439c8b6071ca166f47e6d07` |
| Bootstrap test executable | `ab4d94568069fe0ea85d58686624669f2e02d9554b66e35bae33b2dcc022b3b9` |

No native/actual backend or universal text/metadata-layout acceptance is
claimed for this component; #817 remains open.
