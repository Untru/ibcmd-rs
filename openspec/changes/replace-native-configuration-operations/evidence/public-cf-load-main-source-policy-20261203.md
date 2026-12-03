# Public main CF load uses Source accounting (2026-12-03)

`cf load <tree> <out> --base <archive>` previously selected the bounded
compatibility loader for every base, including ordinary main configurations.
The failing-first integration test at `50590187b3deb55d324967c7c95e424d8cbdc4e0`
built a clean-room Configuration with a CommonModule and a valid BOM-prefixed
2,430,003-byte UTF-8 TextDocument, then exported it with the own CLI. A
module-only change was refused before output publication at **491,520 decoded
bytes / 2,377 packed bytes**, the compatibility 200:1 ratio limit of the
*unchanged* TextDocument. No platform or verification override was present.

The public adapter now first inspects the physical index and four selected
payloads (`root`, its named descriptor, `version`, `versions`). Admission
requires the schema-owned Configuration descriptor and bound non-nil root
identity, plus the standard version structures including the measured
two-unexpanded-pair CF layout. A supplier signature is retained, not treated
as the sole discriminator. `configinfo`/`copyinfo` carriers and unproved
external/research layouts keep their previous compatibility route. Typed
interruption and allocation errors never trigger fallback. The stable
`load_failed` diagnostic remains, with the specific resource diagnostic added.

## Evidence

`file_infobase::direct_cf_load_retains_large_main_template_and_edits_both_source_routes`
passes. In each of the following **generated** carrier cases it performs both
an overlay edit over a high-expansion retained template and a compiled edit of
the template itself, exports each result, and checks the complete logical
archive roster and raw headers/payloads. Only the edited body and `versions`
may differ. Both prior input archives and an occupied output sentinel are
unchanged; a malformed edited root refuses before publication.

| Runtime profile | Physical carrier | Module overlay | Template compile |
|---|---|---|---|
| 8.3.27.2214 | Format15 | exact | exact |
| 8.5.1.1529 | Format15 | exact | exact |
| 8.5.1.1529 | Format16, generated standard semantic preamble | exact | exact |

The Format16 case uses the same logical archive rows in a generated paged
carrier, not an assertion that native 8.3.27 writes this revision. In all three
cases exact XML source comparisons include all files except the derived
ConfigDumpInfo generations. Candidate PATH is empty.

Commands (normal local test scratch, no native run):

```text
cargo test --locked -p ibcmd-rs --test integration file_infobase::direct_cf_load_retains_large_main_template_and_edits_both_source_routes --no-default-features
cargo test --locked -p ibcmd-rs --lib load::base_kind:: --no-default-features
cargo test --locked -p ibcmd-rs --lib commands::cf::tests::load_retains_stable_error_and_precise_source_resource_diagnostic --no-default-features
```

Results: direct route 1/1 (three carrier cases), classifier 3/3 (including
existing independently native-written 27 full-matrix and 85 tiny CFs,
native CFE/EPF without copyinfo/ERF, signed/mismatched roots, service absence,
markers, duplicate and unknown rows), diagnostic 1/1. Existing integration
filters `cf_load_compiled:: cf_overlay:: cf_update::` on the same product pass
27/27 active cases, 1 pre-existing ignored adopted-child case. These include
external-data-processor/report and extension roundtrips. No claim is made that
all external/research compatibility routes have adopted Source accounting or
that a live native runtime is part of this test.
