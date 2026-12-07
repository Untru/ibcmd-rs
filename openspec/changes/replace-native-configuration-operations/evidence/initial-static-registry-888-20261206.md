# Static first-publication registry cohort — #888, 2026-12-06

Base `af1c4d1ec7ef8fadfdbfbac5fa52a75eb41de9e8`. Regression
`6550429ac5e0111ffe9d7684e078a4588dd6d4d8` was run before the change.
Implementation `b4039a58c8ef13bce3310c541bed3c4c6cd85965`; final
tested code `464d5cbb14dd31f50906fd8348aec24c57e74482`
(tree `e523228f061da1f9fcec2090a59b07475c719cb4`).

## Evidence and exact scope

The historical native mixed/auxiliary 27/85 cohort was measured in
`9bcbfeee08211b42a98ae15a803e7ce42a47e64b` (source manifest
SHA-256 `1e7885aca063e88f99a46a7dc48a8656e387c81aa3e0350b2fd241dbf5d3867b`).
Its complete cache replay retained all 64/64 SI bodies. This increment
recovers only five ordinary static descriptor-only families from that
larger observation:

- DocumentNumerator, FunctionalOptionsParameter (one resolved ordinary
  Document Use), Interface, StyleItem; PaletteColor on the measured 8.5
  compatibility. 14 static owners on 8.3.27.2214; 17 on 8.5.1.1529.
- The closed typed descriptor index and actual stored-root layout from
  historical `e4909368e` are essential. The relevant path/name correction
  from `4ac7f6883` is recovered without removing the existing extension
  lookup state. The closed compiler has no host fallback, binds logical
  compatibility independently of physical shape, and refuses ambiguous
  logical names, invalid portable path segments and case aliases before
  writing. Ordinary tolerant source/dump semantics stay separate.
- Verify each added owner's full stored descriptor AST by roundtrip;
  reject unrepresented fields, generated types/children, undeclared bodies
  and unbound references. Registry classes bind at first use in native
  root traversal. The reused `registry.rs` blob
  `06ee2b5a3deb956610526fa0f9dca5bbe41a8b89` is exactly the
  historical `8e480c787` helper shared with #886. No change to
  physical allocation or HelpSearch generation is introduced here.
- The shared palette fix from `899d91809` restores the measured native85
  Violet index 8 tuple `{4,4,{8},5}` (receipt SHA-256
  `c2224e0be41aad37db271062c232d23867922dce02bd70c894636bfffe494ac2`).
  No native27 Violet observation is claimed. A known modern palette
  StyleItem value must have actual modern stored root shape, not merely
  an 8.5 target. That check belongs to first publication, not the generic
  source/export codec.

No network-coupled family, session/security metadata, opaque Role/seed
state, unknown package/body or wider owner shape is admitted. No native
platform tools, real SQL connections, application credentials or licensing
state were used. The historical observation remains a historical oracle;
this increment's own validation is File and synthetic shared-plan proof,
not a new native replay.

## RED → GREEN

The actual own CLI fixture failed on both original profiles with preserved
image/backup: 27 at apply, `first-application schema/service generation for
StyleItem is not implemented`; 85 at import, `unsupported colour "pal:Violet"`.
After the historical graph and palette restoration, both complete cycles
pass. A separate pure regression on `b4039a58c` reproduced
`legacy stored shape accepted modern palette payload on Platform83`.
The final correction refuses that same known native85 palette tuple under
a legacy root on either selected target, while retaining the modern positive
and ordinary legacy control.

The actual File test uses separate tiny mixed/control sources for each
profile, checks native first-use class/record order and exact static
owner IDs/zero flags, all fifteen other SI payloads plus DBNames and
serialized schema bit-for-bit, all physical table names and two existing
application relations with empty verified indexes. Each added XML owner is
present at the expected export path with its exact UUID. Staged/active
exports agree (excluding generation metadata), stage consumes, backup is
exact pre-apply image, repeat changes neither image nor backup.
Each disposable case is Drop-owned and released before the next.

## Verification

| Command (locked/offline) | Result |
| --- | --- |
| `cargo test -p ibcmd-rs --test integration file_infobase::own_file_first_apply --no-default-features` | 3 passed; new actual control+mixed cycles on both profiles, no platform on PATH |
| `cargo test -p ibcmd-restructure-engine --test bootstrap` | 32 passed; native existing cache/schema/registry digests unchanged, static cohort and refusal/shape controls |
| `cargo test -p ibcmd-config-apply --test first_publication` | 5 passed; profile × PostgreSQL/MSSQL clock models, exact preserved rows/staged promotion, source drift refusal |
| `cargo test -p ibcmd-1c-text -p ibcmd-1c-vocab -p ibcmd-metadata-blob -p ibcmd-metadata-model -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-config-apply -p ibcmd-form-native -p ibcmd-moxel --lib` | 14+26+237+95+59+164+238+50+62 passed; three pre-existing ignored engine tests unchanged |
| `cargo test -p ibcmd-schema` | 136 passed |
| `cargo clippy -p ibcmd-1c-text -p ibcmd-1c-vocab -p ibcmd-schema -p ibcmd-metadata-blob -p ibcmd-metadata-model -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings` | passed |
| `cargo fmt --all --check`, `git diff --check` | passed |
| Physical-adapter policy + self-test | passed; original 364 paths and every allowance preserved, 1 empty path added (0 occurrences) |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | passed |
| `cargo xtask affected --base af1c4d1ec7ef8fadfdbfbac5fa52a75eb41de9e8` | passed; targeted suite map and full integration gate required |

The root/integration harness retained its existing 13/49 compile warnings;
no new warning or policy allowance was introduced. The independent integrated
merge gate and real SQL execution remain outside this isolated branch's
claim. This does not complete the broader #817 first/structural acceptance.

## Resource custody

Owned worktree `F:/ibcmd-888-static-registry`, target
`F:/ibcmd-888-static-registry-target`; both verified absent at allocation,
F free 249,058,201,600 bytes, 25 GiB reserve maintained. Only 47 exact pinned
public XMLs (114,831 bytes): 31 static cohort controls, 6 C/D baseline,
one compile-only rights fixture, and 9 small existing metadata-model
regression descriptors. The pin
`e059932b527bc6e7e3f33916a30c225039076588` and each Git blob/copy hash were
checked; no full fixture clone. These checkout-only files are removed with
the owned worktree, not the immutable parent corpus. No actual SQL database
or external application artifacts created.

Every red/green/test/spec/policy temporary root was checked empty and
deleted immediately after its cycle; synthetic File databases, exports and
backups were Drop-owned. One owned target cache was retained only for the
immediate next planned tests. Before final cleanup: 4,046 files,
3,047,914,384 bytes, zero reparse points and no active owned processes.
`cargo clean --target-dir` removed all 4,046 files (2.8 GiB); target and
temporary dirs verified absent. F free before/after:
249,886,715,904 / 252,652,576,768 bytes (parallel workers can also affect
free space). No test output on C/E. Only committed code/tests and this
compact receipt remain; worktree removal is performed after the evidence
commit and checked in the handoff.
