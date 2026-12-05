# Combined managed-form parity, 2026-12-03 (#817)

## Frozen witness

- Public generated `1c-fixtures` pin `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`.
- Candidate `eb15654cac5c9ad1f22eb6c96c3e8a8a8cdc10a3`, `cargo build --locked --profile iter` (Rust 1.95.0), binary SHA-256 `b20040012184e6bb925ecc8272a90d9ad152ec626ae67ed7b65944ae9751152b`.
- Before: candidate `45a93d3362cc26ba420310b865eec82e0121c23e` exported 66 8.5 forms with missing properties (25 structural XML property paths). The isolated observed-scalar CF reproduced the `InputField` `CellMark=IconCircle` loss: native file SHA-256 `2f002ab66e7c947a4fe9ccbd3d5304cc530f99345751000b9da2bce88e3bdfd`, old candidate `21280d3fe8deef3317499f8ca8a2893c0d6efade4941a8711ef8b3c8d443bc27`. XML compilation separately refused both `OEMFixedFont` forms and an exclusively `SelectAll` command exclusion on a dynamic list.

## Rule and test

The scalar witness joins the native stored form records to all 1,794 modern generated XML forms, further distinguishing bound/unbound variants and identical layout revisions. The new schema owns the storage member, value spelling and insertion order. Both codec directions use it. Dynamic-list defaults follow the declared binding type, not a form name; four 8.5 witnesses have an empty counted bag, and all fourteen direct dynamic lists write the ten defaults. Register record-set row-picture binding writes an implicit nil filter. The two OEM font witnesses establish system-font code 1; the dynamic list SelectAll witness has the same native UUID as the ordinary table command. Unsupported codes remain errors.

## Platform-free results

Every run had an empty `PATH`. Decode the fixture `combined/configuration.cf.b64`, run `ibcmd-rs cf export --source-version <dialect>`, then independently `ibcmd-rs cf bootstrap --base-free --platform <build> <combined/native> <new.cf>` and export that CF. Compare the complete source tree by path and SHA-256. The generated export's extra `ConfigDumpInfo.xml` is an infrastructure file, not in the pinned expected tree.

| Platform | Route | Whole expected tree | Form.xml | Missing/changed |
|---|---|---:|---:|---:|
| 8.3.27.2214 | Native CF → own XML | 2,626 / 2,626 | 930 / 930 | 0 |
| 8.3.27.2214 | XML → own CF → own XML | 2,626 / 2,626 | 930 / 930 | 0 |
| 8.5.1.1529 | Native CF → own XML | 4,410 / 4,410 | 1,794 / 1,794 | 0 |
| 8.5.1.1529 | XML → own CF → own XML | 4,410 / 4,410 | 1,794 / 1,794 | 0 |

The machine-readable digest receipt SHA-256 is `007253f0000cce6cf8c7acf23413eac93b3c74b8fe7d1b464568ee011e510ffd`; all four statuses were zero. 8.5 XML bootstrap wrote/validated all 4,382 entries with no errors, removing all three input refusals. The committed integration test `coverage_corpus::combined_managed_forms_match_native_both_profiles` expresses the complete managed-form comparison through the public CLI for both directions. No proprietary configuration or raw native data is added.

All affected package unit gates: 787 passed, 1 pre-existing ignored. Affected clippy `--all-targets -- -D warnings` passed. The isolated base `45a93d3` physical-policy gate already refuses the unbaselined `portable/help_search.rs` file; a read-only differential inventory of the exact final code versus that base shows no new files, no new fingerprint and three removals only. The later integrated Help change carries the missing file registration. This form change adds no policy baseline admission.
