# CalculationRegister managed Forms (#817), 2026-12-04

Generated compact sources from fixture pin
`bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf` contain the declared calculation
chart, recorder and all four calculation registers. The two selected
targets exercise BasePeriod off/on; the other physical owners are unchanged.
No platform source command is used.

The permanent positive planner test on the previous tip refused
`registry-only descriptor has unrepresented child objects`. The typed
register collection census now binds all seven stored classes, including
the separate Recalculation, Template and Form classes, while retaining the
initial physical planner's existing no-inline-members scope. Exact Form
membership is independently checked with the closed source graph. Registry
order is Resource/Attribute/Dimension/Recalculation/Form/Template/Command.
The old chart, recorder, allocation, base-period and generated type service
guards remain in place; the general separate Recalculation lifecycle is not
newly admitted.

`owned_calculation_register_managed_forms_bind_initial_and_existing_sql_plans`
passes 14 directed first/retained states through the MSSQL binder and
portable File/PostgreSQL planner (28 owner-state scores). Its negative
companion independently rejects an assigned unmeasured list-form role and
wrong stored class order for both targets and profiles (eight refusals).
The complete targeted owned test suite passes 33 tests, with one separately
gated live case ignored. Physical-adapter policy and strict OpenSpec pass.

`existing_file_owned_calculation_register_managed_forms_on_both_exact_profiles`
passes seven public own-only transitions per profile (28 owner-state
scores), checking complete canonical XML, each authored raw Form/body
identity, exact physical table definitions and rows, packed DBNames,
inverse Registry, unchanged HelpProps/Synonyms, empty ConfigSave and
byte-identical repeat. There are no added application calculation records.
This is own-only planner/File evidence, not a new live SQL or native oracle.
