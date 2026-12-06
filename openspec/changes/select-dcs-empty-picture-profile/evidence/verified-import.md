# Explicit DCS picture profile: regression evidence

## Native oracle and failing baseline

The existing generated native witnesses are pinned in
`Untru/1c-fixtures@b22f6a1ab15990bf20323e2fd2d20e4395ff0744`:

- `coverage/8.5.1.1150/corpus-nested-composition-contexts`;
- `coverage/8.5.1.1529/combined`.

Their complete `CommonTemplates/CovCompositionStandardPictures/Ext/Template.xml`
is the oracle. No expected XML was regenerated from this change.

On the production baseline `39eb9cc4bb5cc6a1427279e3ed8b6b4dd88f4c54`, adding
the new coverage test without a production change produced one expected
failure. The immutable baseline Windows binary SHA256 was
`d65dcaff192c8433f59de36ab7cf445fa71e823c849267fd07092a1ec2c57955`.
The first differing byte was940: the candidate wrote an empty readable
`d8p1:Picture`, while the1150 native source has an empty `v8ui:Picture`.

## Focused results

```text
cargo test --locked -p ibcmd-platform
  8 passed; missing and unknown XML2.21 policy declarations are refused
cargo test --locked -p ibcmd-compiler dcs_2_21::tests
  20 passed; stored/readable policy, named kinds and unknown-shape controls
cargo test --locked -p ibcmd-rs --test integration coverage_corpus::empty_composition_picture_values_ --no-default-features
  2 passed; complete explicit1150/1529 templates and legacy unprofiled regression
cargo test --locked -p ibcmd-rs --test integration direct_edt_import:: --no-default-features
  2 passed; existing direct-import controls plus the new1150 regression
```

The new direct-import test converts the full1150 public synthetic set to EDT,
removes provenance, and imports it into a new disposable file infobase with
`--verify`. Both explicit `--platform=8.5.1.1150` and the same build supplied
through JSON connection settings succeed. The report must show a positive
number of checked files and identical counts for checked/identical files.

Importing that classic source with explicit1529 must still fail. The test
compares all `1Cv8.1CD` bytes before and after that refusal. It also verifies
that no user-visible XML tree was added to the EDT project.

This was the earlier measured verification policy, superseded for the exact
stored-empty standard appearance Picture by the subsequent actual native
1529 import controls in #817. See
`../../replace-native-configuration-operations/evidence/dcs-parameter-storage-canonicalization-20261203.md`
and `../../replace-native-configuration-operations/evidence/ci-cache-edt-regressions-20261203.md`.
The former cross-build refusal is now an exact native positive readback;
an unknown picture attribute remains an atomic refusal.

These are exporter and real file-import verification results against pinned
native source. They are not a claim of a new native apply run, live PostgreSQL
acceptance or full ERP UH performance measurement. Those separate #773 items
remain open. The complete integrated localCI, independent review and live
GitHub checks are tracked with the integration PR and must finish before merge.
