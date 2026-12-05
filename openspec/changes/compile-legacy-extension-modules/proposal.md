# Compile extension modules from older XML sources

## Why

Extension source trees may use XML dialect 2.17 while the target platform exports 2.20. The current module-body compiler rejects the input dialect before compiling BSL, preventing otherwise supported extension builds. The command-interface path has a separate unsupported case and must not be assumed to work after a module-only change.

## Change

Support only evidence-backed module-body compilation from older source dialects to exact supported target profiles. Distinguish the XML source dialect from the output storage profile and keep other metadata and form paths fail closed unless independently proven. Use ibcmd-rs for source import and export.
