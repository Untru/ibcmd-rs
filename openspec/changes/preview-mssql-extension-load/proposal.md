# Preview MSSQL extension loads without write permission

## Why

Issues #1062 and #1063 report that a read-only plan requires a write capability
and explicit direct-write consent. On a mismatched server the capability error
also hides the actual RAS build.

## What changes

Separate admission for `mssql-load-extension --dry-run` from mutation.
Use the observed 80324 and 80501 formats for preview on 8.5.1.1529.
