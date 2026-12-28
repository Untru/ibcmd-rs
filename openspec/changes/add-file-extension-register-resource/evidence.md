# File 8.3.27.2214 verification

The clean-room scenario of #1555 (13) ran on a disposable ru_RU file
infobase without data separation. A separate 1C:Enterprise client process
performed each application-level check. The initial XML was generated from
the repository's clean-room extension, language and register templates.
The CFE was built with `ibcmd-rs --telemetry cf bootstrap` and installed
once through the application's ConfigurationExtensions API after checking
its SHA-256. The extension was local to the infobase. Its warning flag
was off. No client was connected during import or apply.

- Native registration uses the File template's relation numbers. Using
  a different DBNames ledger for the same schema failed in SDBL because
  the registry's table number was 22 while the reference pointed at 6.
- A subsequent session persisted and read Code A and Score 7 at version
  1.0.0.1. The observed table was `_InfoRg57X1`, with a unique key
  `_InfoRg57_1X1`, string field `_FLD58` and numeric field `_FLD59`.
  Both schema generations were idle. Four current service records remained
  for the active extension, including the registry owner's identity map.
  There was no pending restructuring generation.
- Starting from a named XML export, changing Score from number to string
  alongside the new Boolean resource was refused. The SHA-256 of the entire
  1CD was identical before and after refusal. A new session read A, 7 and
  version 1.0.0.1.
- Repeating the import with Score unchanged, version 1.0.0.2 and the
  minimal Bonus fragment from #1555 succeeded. The update used only
  `ibcmd-rs --telemetry infobase config import --extension=Lab` followed
  by `ibcmd-rs --telemetry infobase config apply --extension=Lab` with
  the same explicit file path and platform version.
- The next session read A, 7, false at 1.0.0.2. Another session wrote true
  and a third read A, 7, true at 1.0.0.2. A new XML export also confirmed
  the version and the new resource. The disposable stand was removed.
