# Nested external data sources on an empty configuration

The input is [1c-fixtures #12](https://github.com/Untru/1c-fixtures/pull/12)
at `bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf`. Use the paired archive and
`native/` tree of `coverage/<profile>/corpus-nested-external-data-source`.
The archive and XML are existing fixture data. All commands below run
ibcmd-rs only, with the matching `--platform` and fresh output paths.

| Operation and readback | 8.3.27.2214 | 8.5.1.1529 |
| --- | ---: | ---: |
| cf export of paired archive | 29/29 | 29/29 |
| cf bootstrap --base-free, cf export | 29/29 | 29/29 |
| cf bootstrap, cf export | 29/29 | 29/29 |
| infobase config import, infobase config export | 29/29 | 29/29 |
| infobase config load of paired archive, infobase config export | 29/29 | 29/29 |

For each file operation use a fresh copy of the empty file infobase.
Each count compares the union of paths and exact bytes, with no missing,
extra or changed source files. The fixture has no ConfigDumpInfo.xml.
The exporter generated that manifest on every route and it is accounted
for separately. No archive byte equivalence or schema apply is claimed.

For each profile, mutate one copy of the complete XML tree per check and
run `cf bootstrap --base-free`. Remove a named table file, remove only its
reference, change the reference namespace, substitute the cube name for
the table name, duplicate the cube reference, add an unknown table property,
remove a dimension table file, or give a table the cube's UUID. All 16
invocations exited with an error and left no output archive.

The regression test is
`metadata_model::external_data_source::tests::source_children_bind_to_the_declared_eds_and_preserve_collection_identity`.
It failed on the unsupported child before the change. The old descriptor
entry point still rejects a graph without explicit initial compilation.
