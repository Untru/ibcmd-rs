# Protected extension source receipt review correction — #897

Review base `b44d5569e75767212a6b4678f2bbe73f2244aa9c`.

Two regressions ran against unchanged production, using the real named
PostgreSQL export command path and a held synthetic wire CAS capture:

```text
cargo test --locked -p ibcmd-rs --lib postgres_named_extension --no-default-features
```

- The CommonPicture body from the measured source decoder's regression emits
  both `Picture.xml` and `Picture/Picture.png`. The complete export was
  refused with `extension writer omitted or added reported files` because the
  per-row observational manifest only named the first path.
- A complete ordinary Catalog + Form metadata descriptor is compiled from
  retained clean-room XML (the `dcs-form-dynamic-list-server-state` seed).
  The `Form.0` body is the independently established opaque radio ChoiceList
  case from `keeps_form_module_but_suppresses_opaque_choice_list_asset`.
  A diagnostic run confirmed the row was Supported with a written module
  but a withheld `Form.xml`. With the complete owner descriptor, the old
  protected export returned success and published the eight-file partial
  tree; the regression failed at `unwrap_err`.

The guarded Source renderer now records all successful paths using
`OutputWriter::recording_written` and `finish_with_written`, including the
dump inventory and secondary assets. This is not a directory traversal
inventing the expected file set. All row dispositions and full typed root
metadata/source-asset inventories must prove complete before a strict
caller can use the receipt. The ordinary report retains its legacy JSON
and per-row output/diagnostic semantics. Native-proven source omissions
and informative notes are not confused with opaque or unknown assets.
Successful extension post-projection only rewrites already written paths;
any projection failure leaves a failed storage disposition and cannot pass
the strict gate. The publisher separately seals and compares identities,
directories, paths and contents to the writer-authorized set.

GREEN: all seven `postgres_named_extension` tests pass, including the
complete CommonPicture eight-file tree and rejection of the actual withheld
form body before publication on both 80327 and 80501; previous saved CFE
native-tree comparison and capture/ownership refusal tests remain intact.

No installed/native platform tool or real SQL server was used. The fixture
graph is synthetic, bound to the retained clean-room source and measured
body layouts, with exact complete CAS digests. A full local gate and
independent review of the final integrated revision remain required.
