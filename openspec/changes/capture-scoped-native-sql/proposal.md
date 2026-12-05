# Capture scoped native SQL operations (#336)

## Why

The remaining ERP УХ attribute and new-database traces need the existing
authorized SQL login, local F-drive artifacts, strict physical snapshots and a
collector scoped to the task's native process on a shared server. The current
kit assumes Windows authentication, trusts certificates implicitly and places
XEL files on C. Joined file-row snapshots also omit non-first-part headers.

## What changes

- Require encrypted capture connections, certificate validation by default and
  explicit opt-in for the local self-signed certificate.
- Support an existing SQL login through a password environment variable and
  SqlCredential without serializing the password into a connection string.
- Allow an explicit native client PID scope and F-drive XEL storage.
- Add opt-in complete physical service-row records and bounded full blob
  retention that refuses incomplete evidence.
- Preserve raw artifacts and fail closed on unknown/lost/incomplete capture facts.
- Measure only the two missing ERP УХ cases; keep private application data local.
