# Integrated profile readiness: #834 and #851 (2026-12-07)

Combined source commit `9fdc56051b683315ec98759c1b69f093f65f65a3`,
tree `e343e58c80f194bb01285da5c174766db52c93ab`, based on master
`a91955a36383cdea03cd1a7a711b126bde68d265`. Both exact contributor
heads remain ancestors; the merge reconciles metadata-model imports and
preserves the current master's legacy SQL dialect refusal and release
guard checks. The existing `e42c48b9` integration corrections remain.

## Offline controls

The pinned `1c-fixtures` revision was `e059932b527bc6e7e3f33916a30c225039076588`.
An initial incomplete fixture checkout caused five missing-file harness
failures. All disappeared on a complete pinned checkout; no tests or expected
outputs were changed. The failed partial worktree was removed.

| Command | Result |
| --- | --- |
| `python -B tests/scripts/edt_release_audit_test.py` on integrated parent `722e24edb` | 21 passed |
| `tools/validate-physical-adapter-policy.ps1` on integrated parent | PASS |
| `cargo fmt --all --check` on integrated parent | PASS |
| `npx --yes @fission-ai/openspec@1.6.0 validate expand-mssql-metadata-generation --strict --no-interactive` on integrated parent | PASS |
| `cargo test --locked -p ibcmd-metadata-model --lib --no-default-features --quiet` | 96 passed |
| `cargo test --locked -p ibcmd-metadata-blob --lib --no-default-features --quiet` | 238 passed |
| `cargo test --locked -p ibcmd-config-apply --lib --no-default-features --quiet` | 271 passed |
| `cargo test --locked -p ibcmd-mssql-live --lib --no-default-features write_policy_comes_from_the_bundled_profile_declaration` | 1 passed; 208 filtered |
| `cargo test --locked -p ibcmd-mssql-live --lib --no-default-features initial_85_dynamic_capability_does_not_enable_other_builds_or_activation_modes` | 1 passed; 208 filtered |

All tests were offline; temporary roots were empty and removed. No database,
native source I/O, actual managed worker or external process control was
performed. No additional capability is claimed by these results.

## Remaining exact-profile acceptance

The installed 8.3.27.2214 profile retains its previously evidenced main
write, dynamic apply and managed-stage capability. The installed 8.5.1.1529
profile is limited to initial and portable existing-module apply; it does
not automatically admit general main write, dynamic apply, managed worker
or LIVE checkpoint. Both boundaries were confirmed by the scoped profile
tests. The exact 8.3.27.2342 runtime used by the original measurements was
not present in the installed platform inventory of this workstation.

The last retained ONLINE SQL-session control in the contributor evidence
identifies `2c6536c3`. Production changes after that revision include the
review fixes to the LIVE continuation, main activation, worker handoff,
observer, profile verification and SQL client. Historical measured evidence
is therefore retained, but cannot be represented as a new exact-integrated
runtime result. The rebase from the exact #851 head to this integrated branch
adds the current master's old 2.17–2.19 SQL staging refusal; it does not
replace the 8.3.27.2342 evidence requirement.

The original PRs remain gated by the exact integrated 8.3.27.2342 live
ONLINE retained-session/rollback, LIVE checkpoint and WORKER generation
controls, complete local CI, release audit and independent review. The
wider #345/#409 criteria are still open. No CI gate is weakened, and no
unsupported platform pair is substituted for the missing observation.
