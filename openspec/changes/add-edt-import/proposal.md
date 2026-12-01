# Direct EDT project import (#555)

Allow `infobase config import` and `infobase create --import` to accept an EDT
project (`DT-INF`, `src`) directly across File (`.1CD`), Microsoft SQL Server,
and PostgreSQL infobases without producing a user-visible intermediate XML
directory.

## Syntax choice

Native `ibcmd` has no EDT project input flag. To keep native XML spelling
unambiguous and consistent with `ibcmd-rs convert`, EDT import uses explicit
format and profile coordinates:

```text
ibcmd-rs infobase config import --source-format edt --source-profile edt-2025.2.3-xml-2.20|2.21 [connection] <edt-project>
ibcmd-rs infobase create --import <edt-project> --source-format edt --source-profile edt-2025.2.3-xml-2.20|2.21 [connection]
```

Omitting `--source-format` keeps the native XML default. Passing
`--source-format edt` without `--source-profile` or passing `--source-profile`
without `--source-format edt` fails command-line parsing before any I/O.
