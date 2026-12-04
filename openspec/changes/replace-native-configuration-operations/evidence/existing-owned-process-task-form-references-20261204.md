# BusinessProcess/Task standard form references (#817), 2026-12-04

The permanent positive test first refused `unmeasured nonnil initial owner
form reference`. Both families use the existing schema-owned six standard
object/list/choice default and auxiliary fields; the actual separately
declared Form graph supplies their identity and service ownership. No new
wire role code or arbitrary XML exception is introduced.

`owned_process_task_managed_forms_bind_standard_reference_roles` passes
48 directed first/retained planner cases (12 transitions, both families,
both exact profiles), including role-only changes, alias role names with the
same cache code, body removal/re-addition and inverse. The MSSQL binder and
portable plan independently compare exact first-publication service
projections, retain allocated schema/DBNames, and refuse drift. The earlier
Task/BusinessProcess negative tests retain dormant UUID loss/alias,
invalid Form envelope and foreign/non-Form reference rejection; the newly
supported valid reference to an actual owned Form is asserted positive.

Both public own-only File tests pass 13 transitions per profile per family
(52 actual lifecycle states), with PATH empty: `existing_file_owned_task_form_standard_roles_preserve_reserved_uuids`
and `existing_file_owned_businessprocess_managed_forms_standard_roles_on_both_exact_profiles`.
Each compares full canonical source, typed HelpProps role and all unrelated
entries, Registry/inverse, unchanged Synonyms and DBNames, physical
definitions and rows, empty ConfigSave and byte-exact repeated apply. The
Task's original two schema-owned dormant UUIDs remain exact at every state.
The intermediate live source RED was specific to a retained Task's role-only
change (DefaultObject to DefaultChoice): source readback still contained
the old default because the whole-owner compiler hint compared the raw
dormant pair to its nil XML reconstruction. The fix uses the existing
strict Task inverse projection, then the existing full compiler restores
the original pair; mandatory source readback still checks the complete tree.

Historical independent 8.5.1.1529 native evidence corroborates the standard
Object/List codes specifically on these two families. A frozen successful
native create/import/apply/export receipt (`c34450191e1ccda19c06c31d41bc3e1dc4d743cf4d1262a891fd26e6808e3288`)
and its unchanged File postimage (`7feb0272f7499f51b7f21670575ef7022ad036509e5a793fd570287588b071e5`)
were inspected read-only by the project FileDb reader. Both a BusinessProcess
and a Task had separate default Object and List Forms with HelpProps
property 1 `{\"B\",1}` and property 16 `{\"N\",0}` / `{\"N\",4}` respectively.
No platform source command was invoked for this work, and the independent
historical witness is not claimed as a new 27-native or live SQL test.

Broad targeted owned test suite passes 34 tests (one live gated case
ignored); the physical-adapter and strict OpenSpec checks pass.
