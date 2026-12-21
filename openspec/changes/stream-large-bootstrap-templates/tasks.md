## 1. Binary template intake

- [x] 1.1 Reproduce the 256 MiB boundary and cover budget refusals (#1368).
  The control in `cf_bootstrap::larger_binary_budget_keeps_the_xml_and_bsl_ceiling`
  failed at `ReaderLimits` with `asset_bytes: 268435457` before the change.
- [x] 1.2 Stream admitted template bodies through validated CF publication (#1368).
- [x] 1.3 Check native framing, output integrity and cleanup. Document limits (#1368).
  The ignored `oversized_binary_template_is_complete_in_the_published_cf`
  verified all 268435457 input bytes and the versions entry on Windows.
