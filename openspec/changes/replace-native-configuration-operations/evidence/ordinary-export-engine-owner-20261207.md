# Ordinary export engine ownership (2026-12-07)

The combined #817/#831 draft exposed a concurrent library-test failure:
`actual_first_install_binds_main_reference_source_to_active_target` read a
different inventory during ordinary File export, while
`selected_validation_preserves_each_backends_original_configuration_writer`
lost its held memory rows and attempted to read from its detached SQL client.
The same run completed the root integration suites. Full local CI reported
45/47, including the separately corrected structural diagnostic failure.

The root full main export, inventory query, selected-object query and
compatibility probes reached the shared process-wide offline rows without
acquiring `ibcmd_cancel::engine()`. Preserve the existing engine owner and
acquire it only at these root call boundaries, not at the shared dump
functions already used under the owner by stored objects and extension
operations. Output reports and sink publication consume captured bytes.
This is ownership of the offline table and storage views, not a claim that
all process-wide platform hints have been eliminated.

## Measured regression

Using the public `tiny.1CD.gz` fixture, each of three concurrent command
tests starts a worker while another thread holds the actual exporter engine.
On the integrated structural merge before the lock change, all three
(`ordinary_main_export{,_info,_objects}_waits_for_engine`) failed because
their commands returned while the engine owner was still held (0.14s total).
With the root locks, all three passed and the complete parallel root library
then passed 1113 tests (7 ignored, 0 failed; 24.50s). The separate original
library failures also passed in three filtered pre-fix reruns, as expected
for an intermittent race; the new targeted tests provide reproducible RED.

```
cargo test --locked -p ibcmd-rs --lib --no-default-features ordinary_main_export
cargo test --locked -p ibcmd-rs --lib --no-default-features -- --quiet
```

Independent review checked the lock boundaries and existing caller ownership:
no new lock is added to named extension export or the lower already-owned
dump functions. No native executables or SQL writes were used. The isolated
test scratch roots and their empty children were verified and removed after
each cycle. The existing single owned integration build cache is reused for
the immediate full CI rerun, then cleaned.
