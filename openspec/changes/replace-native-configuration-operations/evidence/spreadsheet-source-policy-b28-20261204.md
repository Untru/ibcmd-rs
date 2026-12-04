# Retained spreadsheet source staging (B2.8)

On checkpoint `0f7bb6a1b96cc2c871154946e4240e8e36976354`, the
target-aware template patch still selected its standalone eight-MiB
compressed/decoded budget, even when the common main source stage had
selected Source policy. The fresh writer also selected the compatibility
inflation/expansion budget on readback.

The authored regression generates 4,500 ordinary rows with 2 KiB cells
through the existing native-layout MOXCEL writer. The decoded body exceeds
eight MiB; the old body is encoded with a valid uncompressed DEFLATE stream
that independently crosses the compressed bound. Before the fix the
test aborted at `template decoded row exceeds 8 MiB`. Source staging now
preserves the old unpublished language flag for unchanged language settings
without retaining the old cell, preserves identical packed rows exactly,
does not overwrite changed language settings, rejects truncated and trailing
streams even when identical, and propagates typed interruption. The
deliberately selected bounded writer still reports its original template
codec refusal.

The actual shared template stage now carries `StageResources` across the
source read, retained template metadata preimage and packed-row comparison,
fresh MOXCEL construction/readback, the 8.5 spelling conversion and the
retained language patch. The Source validation uses the existing complete
raw-DEFLATE decoder/byte verifier; the strict and compatible MOXCEL readers
reuse their original grammar and borrowed plaintext framing. A second
in-memory root regression uses the retained clean-room AutoFont fixture:
8.3 storage keeps the measured `{7,3,2,90,1,100}` tuple, 8.5 converts it to
`{8,3,2,90,1,100}`, Source and bounded outputs are identical within the old
budget, and cancellation in the conversion produces the typed interruption.

Local evidence:

- `cargo test --locked -p ibcmd-compiler --lib compiler::bodies::mxl`: 20/20.
- `cargo test --locked -p ibcmd-compiler-families --lib template_payload`:
  1/1, including complete-source-stream error handling.
- `cargo test --locked -p ibcmd-rs --lib source_spreadsheet_stage_converts_both_storage_layouts_without_native_runtime --no-default-features`:
  1/1 on the root shared staging adapter.
- `cargo test --locked -p ibcmd-rs --lib spreadsheet_template --no-default-features`:
  4/4, including the base-free stage and stable roundtrip source audit.
- `cargo clippy --locked -p ibcmd-compiler -p ibcmd-compiler-families --all-targets -- -D warnings`:
  passed; `cargo check --locked -p ibcmd-rs --no-default-features` passed
  with existing unrelated root warnings.
- Strict OpenSpec validation, physical-adapter policy guard and diff check
  passed; no baseline or production format change.

This checkpoint removes the named patch and compatibility expansion quotas,
not the independent native grammar byte/depth/count representation bounds or
all inherited allocations inside the layout writer and conversion routines.
Actual own-only File, PostgreSQL and MSSQL import/apply/export cycles on
both profiles are still required. No new infobase was created and no native
source import/export was executed for this increment: the F: lab reserve
was below the required 20 GiB. Existing immutable measurements were not
overwritten. B2.8 and its parent acceptance remain open pending public
cycles and independent review.
