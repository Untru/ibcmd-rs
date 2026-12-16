# Separate extension compatibility from platform support

## Why
An 8.3.27 server can store extensions with different compatibility modes. A
list of mode numbers rejected valid configinfo records on supported builds.

## What changes
Use platform and operation support to select the execution path. Carry the
extension's compatibility value through reads and writes without a mode list.
Validate the actual record layout, feature flags, identity and payloads.
