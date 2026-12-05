# Persistent agent session

## Why

Repeated CLI invocations rebuild the configuration inventory and export caches. Automation of a series of operations needs a long-lived, scriptable session that uses the same engine as the editor, without invoking a vendor tool (issue #845).

## What changes

- Add `ibcmd-rs agent --stdio` using the existing framed JSON-RPC transport and one bound infobase.
- Pin the operator's settings, source, export and recovery roots at launch. The client cannot supply a target, credentials or filesystem roots. Database writes require explicit operator opt-in and per-request confirmation.
- Reuse the session-owned inventory and bounded export cache, and invalidate the session after attempted database publication. Keep the existing isolated SQL staging worker and admission checks.
- Document the protocol, refusal cases, external SSH transport and tests.
