# Integrated first-publication checkpoint

The production revision `fe2baae478a3570a28120df92c3a54fb60faa581`
integrates the independently reviewed Report/DataProcessor, InformationRegister
(including the native hidden-property comparison), Sequence, DocumentJournal,
AccumulationRegister, empty ExternalDataSource and ordinary CF Source
components. Empty IntegrationService uses the separately measured four
frozen native layouts; its unmeasured multi-owner layout remains an explicit
pending semantic task, not a completed feature.

The integrated candidate's exact artifact mapping was compiled on the
repository's pinned Rust toolchain. The read-only helper, without invoking
native tools, repeated 190 valid historical and accumulation-register cases,
and a separate eight-case EDS helper repeated all admitted EDS controls.
All **198 valid cases** matched complete native DBNames, DBSchema, 16 SI
rows (3,168 total) and promoted CONFIG. Seven captured native stages have
invalid versions pair counts; all remain strict refusals. Four genuinely
failed native AR probes are not counted as successfully staged cases.

All four frozen combined Coverage stages, both platforms and locales,
now advance through InformationRegister and AccumulationRegister to the
next unsupported `ChartOfCharacteristicTypes` family. Their original
stage SHA-256 values are unchanged. This is a read-only admission checkpoint,
not whole Coverage apply/roundtrip acceptance.

`cargo test --locked -p ibcmd-restructure-engine --test bootstrap` passed
146/146 and the policy guard passed. The merge preserves the root's 420
existing guard scopes and adds only the already reviewed empty AR source
scope and six explicitly approved native XDTO XML-policy increments.
`ebcd07f6823d2e981721aa42bdaa3e50a0b9e790` adjusts two test-only mechanical
merge issues without changing the candidate's production bytes.

| Receipt | SHA-256 |
|---|---|
| integrated-fe2baae4-replays/summary.json | 626248c631c910a8f58732ac596877e9dffd6a7cbdb83d64f83925289f183c75 |
| EDS existing controls | a822283a61a73fc88feef8145554620e89f9ad5d132516db40c8b49ffce8627f |
| EDS individually successful partial controls | 0d5400bead02aab03406b773754bf50d7bf5d19cfc8d075d6629cf13f69c4424 |
| EDS followup controls | 89879abb808d64ce47ec0ffbd9bd4de2d28411dd0663c49a0b9065f1e14362c5 |
| coverage-first-apply-preflight-fe2baae4.json | 405e7eff71c01e714403f96ff31800436d73ad41e2e399ef774f710a5445f03d |
| integrated-fe2baae4-stage-hash-check.json | cf8d7a5245411f6e4d2245184ec8b70c09ab828526e85efbff2d0e264ceebcd3 |
| integrated-ar-ir-bootstrap.log | c9fa02c5333eeB107fd0998de22d01573affd1f476089adf5c1515fa5ee69595 |
| integrated-ar-ir-artifacts.jsonl | 99ba9c614e0a56230d61748040a56465b5e514c1ae44490cd8f9d9939f537e32 |
| integrated-ar-ir-policy.log | b40fcc951a5cd09672416afd034906ff4743c8939439c8b6071ca166f47e6d07 |
| exact native replay executable | 9250af763c777342c007ff6c3dfa6e889f1abd5d64254e71456d9b73f08bc5c7 |
| exact EDS replay executable | 1513d67347aa52d229ae605525dad33b854095695f2ad05a3dae3f5847639066 |
| exact full Coverage preflight executable | a4c32a6a843092213f07576dd84813bd523553cd0b66f2047a83f0c4b3934b4a |

The earlier 28 File apply/readback/backup/repeat and four SQL first-apply
and recovery receipts remain scoped to the prior integrated checkpoint,
and the 32 AR physical File receipts to its reviewed preceding branch.
The integrated AR/EDS/IntegrationService live SQL and complete lifecycle
are not established by these planner replays. #817 remains open.
