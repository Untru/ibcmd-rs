# Recover a first PostgreSQL metadata-only publication

The first recovery path targets a publication with an initial complete
stage, no generated application relations and no initial table rows. It
reuses the existing logical row preimages and the executor's bound
ordinary relation inventory. A sealed artifact records the database
identity, held relation identities and core definitions. Both manifest
and pack content are bound to the seal before commit.

Recovery re-reads the exact postimage on one locked connection. It builds
the source snapshot by reversing the recorded changes and comparing it
to the original fingerprint. It reuses the existing snapshot writer
and verifies the restored snapshot and retained physical state before
commit. An unsealed preimage or later modification causes refusal.

Archived first-publication manifests document the earlier full preimage
format. The read-only archive replay checks their pack, storage scope,
typed no-seed plan and relation inventory. Recovery through the public
command requires the new bound artifact.
