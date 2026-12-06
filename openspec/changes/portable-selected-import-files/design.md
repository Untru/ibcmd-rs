## Context and decision

Use `select_native` to authorize the exact listed files. The ordinary File and
PostgreSQL routes read complete physical Config rows through their existing
snapshot owners; unlike first apply, they validate the native versions
inventory without requiring counted-only versions encoding. Bind a selected
existing owner by the stored metadata model's exact path, name, kind and UUID.
Reuse schema-owned module storage routes and the existing module/CommonModule
metadata codecs rather than constructing an XML tree from the target.

For the measured module route, stage the selected body, owner, root, version,
and updated versions. Only selected descriptor/body/service keys are copied;
the source descriptor is not compiled if it was not selected. A listed
CommonModule descriptor expands its present source body according to the
native selection contract. StageGuard compares the staged-state export with
immutable held selected bytes, so `--no-check` cannot skip publication checks.

File publishes the one ConfigSave table using the same descriptor fingerprint
and source-custody callback at both atomic replacement gates. PostgreSQL
pre-admits ordinary local core relations before locking, verifies OIDs again
under the held transaction, checks service definitions, and COPYs only the
previously empty ConfigSave with a verified row-count receipt. A complete
postimage comparison includes the inserted headers/payload and every other
held service row; source custody and the explicit COMMIT receipt are required.

## Boundaries

No whole-target temporary XML/CF, automatic apply, native executable,
security/extension-state write, or deletion is part of this change. An occupied
stage, new owner/body, unsupported asset or dynamic/incomplete generation
fails before publication. The PostgreSQL name-based lock cannot atomically
acquire an object by a previously observed OID; a changed identity is refused
under the locks before any DML. Tests use disposable File databases and a
synthetic loopback protocol endpoint, not a live SQL service.
