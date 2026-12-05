# Typed reference-owner managed Forms (#817), 2026-12-04

This tranche extends the same retained separately-owned Form contract to
Enum, ExchangePlan, ChartOfCharacteristicTypes, ChartOfAccounts, and
ChartOfCalculationTypes. Source provenance is the pinned public fixture
gitlink `bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf`; new Form identities and
edits are generated in the tests. Neither the platform nor its source tools
participate in these tests. The role vocabulary and ordering are the existing
schema-owned named Form-role contract, not a new family/name heuristic.

## Failing first

On the pre-change owned-Form implementation (`7ea91b8f3`), the new
first-publication control failed with `registry-only descriptor has
unrepresented child objects`. After closing the Form member accounts, the
reference-bearing companion failed with `unmeasured nonnil initial owner
form reference`; after admitting the shared named roles it exposed the
calculation chart's former default-reference nil-property guard. Both
positive controls now complete independently for both profiles.

## Own-path proof

`owned_wide_reference_managed_forms_bind_initial_and_existing_sql_plans`
and `owned_wide_reference_managed_forms_bind_default_and_auxiliary_roles`
exercise 28 directed combined transitions (14 for nil refs, 14 for named
default/auxiliary refs; five families in every state). Each independently
plans first publication for the expected source; MSSQL's physical binder
and the shared portable File/PostgreSQL planner must reproduce Registry,
HelpProps and Synonyms, consume the complete stage, preserve packed DBNames
and both schemas, and reject stale cache preimages. The non-distributed
ExchangePlan includes a real typed Node allocation and the exact physical
relation census. Cross-owner Form references have a separate negative
control for each family and profile.

`existing_file_owned_reference_layout_managed_forms_on_both_exact_profiles`
passes with PATH empty on 8.3.27.2214 and 8.5.1.1529, nine directed public
import/apply/export states each (90 individual family-state scores): add,
change body only, restore, change owner reference only, change Form
descriptor and body, restore, remove body, restore body, remove Form.
Checks include complete canonical source without volatile ConfigDumpInfo,
all nonservice definitions and rows, packed DBNames, individual physical
descriptor/body presence and typed Form-role HelpProps entry, complete
inverse caches, empty ConfigSave and byte-identical repeat apply. The
before/post state is calculated from the test's generated source, not
inferred from candidate success. The old source shapes have no owned
forms; default role is List for Enum and Object for the other four;
AuxiliaryChoiceForm independently selects Choice for all five.

Commands:

```text
cargo test --locked -p ibcmd-config-apply --lib owned_wide_reference_managed_forms
cargo test --locked -p ibcmd-rs --test integration existing_file_owned_reference_layout_managed_forms_on_both_exact_profiles --no-default-features
pwsh -File tools/validate-physical-adapter-policy.ps1
npx --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive
```

The physical-adapter guard and strict OpenSpec validation pass. These are
own-only first/retained and planner proofs, not new independent native
oracles or live SQL execution for these five families. The existing
distributed registration gate remains independently enforced; no remote
node registration change is claimed. Specialized owners and ordinary
non-managed Form/body variants remain separate scope.
