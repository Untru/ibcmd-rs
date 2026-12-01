# File export acceptance for 0.7.0

Measured on 2026-12-01 for #373, after integrating #752, #771 and the
accepted parity changes. Product source: `660e9e54cb31d37f2f15176c73d2de16adc77fc6`.
All four complete exported trees match byte for byte, including
`ConfigDumpInfo.xml`; no file, property, line ending or namespace is excluded.

| Configuration | Platform | Native files | Equal files | Changed / missing / extra |
| --- | --- | ---: | ---: | --- |
| БСП 3.1.11.466 | 8.3.27.2214 | 9,175 | 9,175 | 0 / 0 / 0 |
| ERP Управление холдингом 3.3.3.3 | 8.3.27.2214 | 140,709 | 140,709 | 0 / 0 / 0 |
| БСП 3.1.11.466 | 8.5.1.1529 | 9,175 | 9,175 | 0 / 0 / 0 |
| ERP Управление холдингом 3.3.3.3 | 8.5.1.1529 | 140,712 | 140,712 | 0 / 0 / 0 |

The [sanitized measurement](filedb-release-070-final-20261201.md) records the
input CF hashes, both tool hashes, source revision, counts and complete tree
digests. Application files, object paths, CF/1CD files and machine paths are
not published. The installed 8.3.27.2214 is the maintainer-authorized
replacement for 8.3.27.2342; these results do not claim execution on 2342.

## Method

Each reference was created from the official input CF and applied by the
corresponding native platform in a new disposable file infobase. Both
exporters read that same completed database. Native work directories and
output directories were separate for every case.

```text
<native-ibcmd> infobase create --db-path=<scratch>/db --create-database --locale=ru_RU --load=<input.cf> --apply --force --data=<scratch>/native-data
<native-ibcmd> infobase config export --db-path=<scratch>/db <scratch>/native --data=<scratch>/native-data
cargo build --locked --profile iter
<built-ibcmd-rs> infobase config export --db-path=<scratch>/db --platform=<exact-build> <scratch>/ours
```

The product process used `LANG=ru_RU.UTF-8`; the native process inherited
the Windows environment, and all infobases were created with `ru_RU`.
Every file was compared by its complete bytes. SHA-256 inventories and tree
digests provide independent retained receipts. Independent reads were
parallelized for the large ERP trees; the comparison and ordering rules
were unchanged.

The binary prints the package version, not a Git revision. Its source was
verified through the build log and an unchanged tracked product tree at
the revision above; its SHA-256 is recorded in the measurement. This is
not a claim that an embedded Git stamp was checked.

## Scope and related regression evidence

This is acceptance of file-infobase **export** for the four configurations
above, not a new measurement of SQL import/apply or a claim that every
Coverage variant is equal. Earlier ERP 3.3.5.1 results are not substituted
for this matrix.

Permanent clean-room witnesses cover standard style ordering, Catalog
bilingual paths, restricted nil list parameters, modern button defaults,
and native 8.5 stored table/spreadsheet bodies exported by 8.3.27. The
profile filter retains only the measured DeselectAll rule. The unproven
ClearTableMarksAppearance ownership rule is tracked separately in #776;
it is not part of the new profile filter or credited as covered here.

The V76 configuration-root admission rule for XML 2.20 remains unchanged.
The cross-version body witnesses explicitly retain that refusal; they do
not claim complete conversion of an unadmitted root profile.
