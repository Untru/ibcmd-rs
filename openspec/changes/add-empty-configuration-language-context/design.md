# Design

`IBCMD_RS_1C_CONF` is a filesystem path to the exact conf.cfg selected by
the caller. The exporter reads only SystemLanguage. The selected file can
be copied to a standalone host. Neither the database locale nor the requested
platform profile participates in the selection.

A nonempty `IBCMD_RS_LANGUAGE` takes precedence. A missing SystemLanguage
setting or the value System defers to the existing operating-system language
resolver. The portable exporter has templates for ru and en. Other values,
duplicate settings, and unreadable files fail the empty export before writes
begin. There is no filesystem discovery or resource-file lookup.
