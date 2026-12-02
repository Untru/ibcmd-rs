# Select interface translation parts

## Why

Issue #819 asks for independent control of visible metadata and resource
captions and user-facing `NStr` strings for each target language. Release
builds and editor previews need to use the same settings.

## What changes

- Extend the shared translation profile with target-specific interface parts.
- Allow the CLI to run a saved profile or select parts for an individual run.
- Preserve the existing interface defaults and the separate model conversion.
- Document all public CLI parameters and how platform-compatible parameters
  differ by command from ibcmd-rs extensions.
