# Decisions

The shared apply check classifies CommonModule as owning no stored data
([rules](../../../crates/ibcmd-apply-check/src/apply_check/rules.rs),
[measurements](../../../docs/apply/restructuring-check.md)). Sending its flag
to the Catalog planner asks for an unrelated schema transition. Allowing every
harmless descriptor change would also admit unverified combinations.

Use the held File snapshot to bind the declared module, the explicit boolean
transition and the version map. The observed patch contains the descriptor,
root, version and versions. Verify the unchanged inventory and unrelated
versions while allowing the service entries to advance. Use the existing
guarded publication and backup path. Leave structural build selection intact,
including on 8.5.1.1150.

# Risks and checks

A pending export can hide a stale active value. Compare the active CF saved
with `--db` before and after apply, then repeat apply and check the file and
backup hashes. Keep the version index separate from the source comparison.
Investigate other changes under the existing evidence and parity rules.
These synthetic checks alone establish neither native parity nor completion
of #1437 or #1487.
