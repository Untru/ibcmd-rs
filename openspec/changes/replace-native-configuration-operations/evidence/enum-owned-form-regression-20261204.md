# Enum owned managed Form bootstrap regression (#817)

The complete bootstrap suite first exposed the obsolete test
`enumerations::initial_enum_refuses_unrepresented_owned_form_references`:
the second assertion expected `enumeration owned children` when its generated
owner declared a managed Form descriptor but did not supply that Form's body.
The same exact targeted test on base `893bfc64ea0dd3fe13d65be349278e8e868786d7`
reproduced the failure at `enumerations.rs:671`; it is independent of the
retained FunctionalOption changes.

The current first-application engine explicitly supports the generic
Enum-owned Form descriptor/collection route. It still correctly refuses the
original missing descriptor and the precise missing declared bundle. The
test preserves both negatives and then supplies the already generated valid
managed Form bundle from the same profile (empty managed body plus simple
standalone module, no foreign owner references). The positive plan must keep
the original physical application tables, retain the exact declared asset,
and register the new Form under the Enum's UUID, exact measured collection
class, and declared name.

`cargo test --locked -p ibcmd-restructure-engine --test bootstrap initial_enum_binds_owned_managed_form_and_refuses_missing_descriptor_or_bundle --no-default-features`
passes on both profiles within one test. No production code, baseline,
fixture repository, native source operation or platform executable changed.
