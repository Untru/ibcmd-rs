# Admission and verification

Preview still requires an exact RAS build, registered infobase, verified SQL
fingerprint and known CAS storage format. All supported write profiles can
preview their existing formats. A preview-only exception for 8.5.1.1529
covers format 80501 from the measured storage probe in
`../enable-extension-apply-851150/evidence/native-publication-851529.md`.
An active extension on the exact 1529 server also yielded an 80324 manifest
and a complete export (69 logical entries, 70 files, no opaque entries).
Sharing the write capability would also enable publication and activation
without evidence. The exception only reaches the in-memory plan.
Unknown profiles and unsupported structural changes still fail closed.

## Verification

Run `mssql-load-extension --dry-run` without `--allow-non-lab` against
the registered target. Compare counts and checksums of ConfigCAS and
ConfigCASSave before and after. The live checks on 2026-12-12 returned:

| RAS agent | Claimed build | Input | Result |
| --- | --- | --- | --- |
| 8.5.1.1529 | 8.5.1.1529 | 80324 export with a version edit | 70 rows planned, executed false |
| 8.5.1.1150 | 8.5.1.1529 | Same invocation as #1062 | Build mismatch |
| 8.5.1.1150 | 8.5.1.1150 | Four selected files from #1064 | 362 rows planned, executed false |

Both table signatures stayed unchanged in each case. No activation or
write was attempted. The 80501 check is covered by profile tests and
the existing publication measurement, not a second live preview.
